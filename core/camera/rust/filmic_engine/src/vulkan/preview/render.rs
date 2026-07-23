use ash::vk;

use super::{
    MAX_FRAMES_IN_FLIGHT, PreviewPipeline,
    guards::{AhbResourceGuard, DescriptorSetGuard, FrameData},
};
use crate::vulkan::pipeline::PushConstants;

impl PreviewPipeline {
    /// Renders a preview frame.
    ///
    /// # Safety
    /// `ahb_ptr` must be a valid pointer to an AHardwareBuffer.
    pub unsafe fn render(
        &mut self,
        ahb_ptr: *mut ndk_sys::AHardwareBuffer,
        lut: Option<&crate::vulkan::memory::GpuImage3D>,
        thermal_throttled: bool,
    ) -> Result<(), String> {
        // SAFETY: Caller guarantees ahb_ptr is valid. All Vulkan handles are owned by this pipeline.
        unsafe {
            ndk_sys::__android_log_print(
                ndk_sys::android_LogPriority::ANDROID_LOG_ERROR.0 as _,
                c"RustFilmic".as_ptr(),
                c"Entering render".as_ptr(),
            );

            let mut format_props = vk::AndroidHardwareBufferFormatPropertiesANDROID::default();
            let mut ahb_props = vk::AndroidHardwareBufferPropertiesANDROID::builder()
                .push_next(&mut format_props)
                .build();

            let fn_ptr = self.ahb_fn.get_android_hardware_buffer_properties_android as *const ();
            if fn_ptr.is_null() {
                return Err(
                    "Vulkan: get_android_hardware_buffer_properties_android is null".to_string(),
                );
            }

            let result = (self.ahb_fn.get_android_hardware_buffer_properties_android)(
                self.common.device.handle(),
                ahb_ptr as *const _,
                &mut ahb_props as *mut _,
            );
            if result != vk::Result::SUCCESS {
                return Err(format!(
                    "Failed to get AHardwareBuffer properties: {:?}",
                    result
                ));
            }

            let external_format = if format_props.format == vk::Format::UNDEFINED {
                format_props.external_format
            } else {
                0
            };

            if external_format != self.current_external_format {
                self.recreate_pipeline(
                    external_format,
                    format_props.suggested_ycbcr_model,
                    format_props.suggested_ycbcr_range,
                    format_props.sampler_ycbcr_conversion_components,
                    format_props.suggested_x_chroma_offset,
                    format_props.suggested_y_chroma_offset,
                )?;
            }

            self.common
                .device
                .wait_for_fences(
                    &[self.in_flight_fences[self.current_frame]],
                    true,
                    super::GPU_FENCE_TIMEOUT_NS,
                )
                .map_err(|e| format!("Failed to wait for fences: {:?}", e))?;
            ndk_sys::__android_log_print(
                ndk_sys::android_LogPriority::ANDROID_LOG_ERROR.0 as _,
                c"RustFilmic".as_ptr(),
                c"Fences waited successfully".as_ptr(),
            );

            if let Some(old_data) = self.frame_data[self.current_frame].take() {
                let mut sets_to_free = vec![old_data.descriptor_set];
                if old_data.ycbcr_descriptor_set != vk::DescriptorSet::null() {
                    sets_to_free.push(old_data.ycbcr_descriptor_set);
                }
                self.common
                    .device
                    .free_descriptor_sets(self.common.descriptor_pool, &sets_to_free)
                    .map_err(|e| format!("Failed to free descriptor sets: {:?}", e))?;
                self.common
                    .device
                    .destroy_image_view(old_data.ahb_view, None);
                self.common.device.destroy_image(old_data.ahb_image, None);
                self.common.device.free_memory(old_data.ahb_memory, None);
                old_data.film_sim_buffer.destroy(&self.common.device);
            }

            let (image_index, is_suboptimal) = match self.swapchain_loader.acquire_next_image(
                self.swapchain,
                u64::MAX,
                self.image_available_semaphores[self.current_frame],
                vk::Fence::null(),
            ) {
                Ok(result) => result,
                Err(e)
                    if e == vk::Result::ERROR_OUT_OF_DATE_KHR
                        || e == vk::Result::ERROR_SURFACE_LOST_KHR =>
                {
                    let msg = format!("Vulkan: acquire_next_image returned {:?}", e);
                    let c_msg = std::ffi::CString::new(msg)
                        .expect("log message must not contain null bytes");
                    ndk_sys::__android_log_print(
                        ndk_sys::android_LogPriority::ANDROID_LOG_WARN.0 as _, // WARNING
                        c"RustFilmic".as_ptr(),
                        c_msg.as_ptr(),
                    );
                    return Ok(());
                }
                Err(e) => {
                    return Err(format!(
                        "Vulkan: Failed to acquire swapchain image: {:?}",
                        e
                    ));
                }
            };

            if is_suboptimal {
                let c_msg = c"Vulkan: acquire_next_image returned suboptimal";
                ndk_sys::__android_log_print(
                    ndk_sys::android_LogPriority::ANDROID_LOG_WARN.0 as _, // WARNING
                    c"RustFilmic".as_ptr(),
                    c_msg.as_ptr(),
                );
            }

            self.common
                .device
                .reset_fences(&[self.in_flight_fences[self.current_frame]])
                .map_err(|e| format!("Failed to reset fences: {:?}", e))?;

            let mut desc = std::mem::MaybeUninit::uninit();
            ndk_sys::AHardwareBuffer_describe(ahb_ptr, desc.as_mut_ptr());
            let desc = desc.assume_init();

            let mut external_memory_info = vk::ExternalMemoryImageCreateInfo::builder()
                .handle_types(vk::ExternalMemoryHandleTypeFlags::ANDROID_HARDWARE_BUFFER_ANDROID);

            let mut external_format_info =
                vk::ExternalFormatANDROID::builder().external_format(external_format);

            // Use actual Vulkan format when available, UNDEFINED for opaque/YUV
            let image_format = if external_format == 0 {
                format_props.format
            } else {
                vk::Format::UNDEFINED
            };

            let mut image_create_info = vk::ImageCreateInfo::builder()
                .image_type(vk::ImageType::TYPE_2D)
                .format(image_format)
                .extent(vk::Extent3D {
                    width: desc.width,
                    height: desc.height,
                    depth: 1,
                })
                .mip_levels(1)
                .array_layers(1)
                .samples(vk::SampleCountFlags::TYPE_1)
                .tiling(vk::ImageTiling::OPTIMAL)
                .usage(vk::ImageUsageFlags::SAMPLED)
                .sharing_mode(vk::SharingMode::EXCLUSIVE)
                .push_next(&mut external_memory_info);

            // Only chain external format for opaque/YUV buffers
            if external_format != 0 {
                image_create_info = image_create_info.push_next(&mut external_format_info);
            }

            let ahb_image = self
                .common
                .device
                .create_image(&image_create_info, None)
                .map_err(|e| format!("Failed to create image: {:?}", e))?;

            let mut import_info =
                vk::ImportAndroidHardwareBufferInfoANDROID::builder().buffer(ahb_ptr as *mut _);

            let mem_props = self
                .instance
                .get_physical_device_memory_properties(self.pdevice);
            let mut memory_type_index = 0;
            for i in 0..mem_props.memory_type_count {
                if (ahb_props.memory_type_bits & (1 << i)) != 0 {
                    memory_type_index = i;
                    break;
                }
            }

            let alloc_info = vk::MemoryAllocateInfo::builder()
                .allocation_size(ahb_props.allocation_size)
                .memory_type_index(memory_type_index)
                .push_next(&mut import_info);

            let ahb_memory = self
                .common
                .device
                .allocate_memory(&alloc_info, None)
                .map_err(|e| format!("Failed to allocate memory: {:?}", e))?;
            let mut ahb_guard = AhbResourceGuard::new(&self.common.device, ahb_image, ahb_memory);

            self.common
                .device
                .bind_image_memory(ahb_image, ahb_memory, 0)
                .map_err(|e| format!("Failed to bind image memory: {:?}", e))?;

            let mut conversion_holder =
                vk::SamplerYcbcrConversionInfo::builder().conversion(self.ycbcr_conversion);

            let mut view_info = vk::ImageViewCreateInfo::builder()
                .image(ahb_image)
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(image_format)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                });

            // Only attach YCbCr conversion for opaque/YUV formats
            if external_format != 0 {
                view_info = view_info.push_next(&mut conversion_holder);
            }

            let ahb_view = self
                .common
                .device
                .create_image_view(&view_info, None)
                .map_err(|e| format!("Failed to create image view: {:?}", e))?;
            ahb_guard.set_ahb_view(ahb_view);

            let mut descriptor_guard =
                DescriptorSetGuard::new(&self.common.device, self.common.descriptor_pool);
            // --- Pass 1: YCbCr conversion (only when external_format != 0) ---
            if external_format != 0 {
                let ycbcr_layouts = [self.ycbcr_descriptor_set_layout];
                let ycbcr_alloc_info = vk::DescriptorSetAllocateInfo::builder()
                    .descriptor_pool(self.common.descriptor_pool)
                    .set_layouts(&ycbcr_layouts);
                let ycbcr_set = self
                    .common
                    .device
                    .allocate_descriptor_sets(&ycbcr_alloc_info)
                    .map_err(|e| format!("Failed to allocate YCbCr descriptor sets: {:?}", e))?[0];
                descriptor_guard.set_ycbcr_descriptor_set(ycbcr_set);

                let ycbcr_input_info = [vk::DescriptorImageInfo::builder()
                    .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                    .image_view(ahb_view)
                    .sampler(self.ycbcr_sampler)
                    .build()];
                let ycbcr_output_info = [vk::DescriptorImageInfo::builder()
                    .image_layout(vk::ImageLayout::GENERAL)
                    .image_view(self.ycbcr_rgba_image.view)
                    .build()];

                let ycbcr_writes = [
                    vk::WriteDescriptorSet::builder()
                        .dst_set(descriptor_guard.ycbcr_descriptor_set())
                        .dst_binding(0)
                        .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                        .image_info(&ycbcr_input_info)
                        .build(),
                    vk::WriteDescriptorSet::builder()
                        .dst_set(descriptor_guard.ycbcr_descriptor_set())
                        .dst_binding(1)
                        .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                        .image_info(&ycbcr_output_info)
                        .build(),
                ];
                self.common
                    .device
                    .update_descriptor_sets(&ycbcr_writes, &[]);
            }

            // --- Pass 2: Film grade descriptor set ---
            let layouts = [self.descriptor_set_layout];
            let alloc_info = vk::DescriptorSetAllocateInfo::builder()
                .descriptor_pool(self.common.descriptor_pool)
                .set_layouts(&layouts);
            let film_grade_set = self
                .common
                .device
                .allocate_descriptor_sets(&alloc_info)
                .map_err(|e| format!("Failed to allocate descriptor sets: {:?}", e))?[0];
            descriptor_guard.set_descriptor_set(film_grade_set);

            // When external_format != 0, film_grade reads from ycbcr_rgba_image (the RGBA result)
            // instead of ahb_view directly.
            let film_grade_input_view = if external_format != 0 {
                self.ycbcr_rgba_image.view
            } else {
                ahb_view
            };

            let input_image_info = [vk::DescriptorImageInfo::builder()
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .image_view(film_grade_input_view)
                .build()];

            let output_image_info = [vk::DescriptorImageInfo::builder()
                .image_layout(vk::ImageLayout::GENERAL)
                .image_view(self.intermediate_image.view)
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

            let mut writes = vec![
                vk::WriteDescriptorSet::builder()
                    .dst_set(descriptor_guard.descriptor_set())
                    .dst_binding(
                        crate::vulkan::shader_bindings::film_grade_image_preview::INPUT_TEX,
                    )
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&input_image_info)
                    .build(),
                vk::WriteDescriptorSet::builder()
                    .dst_set(descriptor_guard.descriptor_set())
                    .dst_binding(
                        crate::vulkan::shader_bindings::film_grade_image_preview::OUTPUT_TEX,
                    )
                    .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                    .image_info(&output_image_info)
                    .build(),
                vk::WriteDescriptorSet::builder()
                    .dst_set(descriptor_guard.descriptor_set())
                    .dst_binding(crate::vulkan::shader_bindings::film_grade_image_preview::LUT_TEX)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&lut_info)
                    .build(),
                vk::WriteDescriptorSet::builder()
                    .dst_set(descriptor_guard.descriptor_set())
                    .dst_binding(crate::vulkan::shader_bindings::film_grade_image_preview::LUT_SAMP)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .image_info(&samp_info)
                    .build(),
            ];

            let input_sampler = if self.current_external_format != 0 {
                self.ycbcr_sampler
            } else {
                self.common.lut_sampler
            };
            let input_samp_info = [vk::DescriptorImageInfo::builder()
                .sampler(input_sampler)
                .build()];
            writes.push(
                vk::WriteDescriptorSet::builder()
                    .dst_set(descriptor_guard.descriptor_set())
                    .dst_binding(
                        crate::vulkan::shader_bindings::film_grade_image_preview::INPUT_SAMP,
                    )
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .image_info(&input_samp_info)
                    .build(),
            );

            // Create FilmSimUniforms buffer for this frame (the old one was freed with frame_data above)
            let film_sim_buffer = crate::vulkan::memory::GpuBuffer::new(
                &self.instance,
                self.pdevice,
                &self.common.device,
                size_of::<crate::vulkan::pipeline::FilmSimUniforms>() as u64,
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )
            .map_err(|e| format!("Failed to create film_sim_buffer: {:?}", e))?;

            // Update FilmSimUniforms buffer
            let recipe = crate::recipe::get_active_recipe();
            let uniforms = crate::vulkan::pipeline::FilmSimUniforms {
                matrix: recipe.color_matrix_array(),
                saturation: recipe.saturation,
                padding: [0.0; 3],
            };
            film_sim_buffer
                .write_data(&self.common.device, &[uniforms])
                .map_err(|e| format!("Failed to write film sim uniforms: {:?}", e))?;

            let film_sim_buffer_info = [vk::DescriptorBufferInfo::builder()
                .buffer(film_sim_buffer.buffer)
                .offset(0)
                .range(vk::WHOLE_SIZE)
                .build()];
            writes.push(
                vk::WriteDescriptorSet::builder()
                    .dst_set(descriptor_guard.descriptor_set())
                    .dst_binding(crate::vulkan::shader_bindings::film_grade_image_preview::FILM_SIM)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                    .buffer_info(&film_sim_buffer_info)
                    .build(),
            );

            self.common.device.update_descriptor_sets(&writes, &[]);

            let cmdbuf = self.command_buffers[self.current_frame];
            let begin_info = vk::CommandBufferBeginInfo::builder()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
            self.common
                .device
                .begin_command_buffer(cmdbuf, &begin_info)
                .map_err(|e| format!("Failed to begin command buffer: {:?}", e))?;

            let barrier = vk::ImageMemoryBarrier::builder()
                .src_access_mask(vk::AccessFlags::empty())
                .dst_access_mask(vk::AccessFlags::SHADER_READ)
                .old_layout(vk::ImageLayout::UNDEFINED)
                .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(ahb_image)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                });
            self.common.device.cmd_pipeline_barrier(
                cmdbuf,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[barrier.build()],
            );

            // --- Pass 1: YCbCr conversion (only when external_format != 0) ---
            if external_format != 0 {
                // Transition ycbcr_rgba_image to GENERAL for storage write
                let ycbcr_out_barrier = vk::ImageMemoryBarrier::builder()
                    .src_access_mask(vk::AccessFlags::empty())
                    .dst_access_mask(vk::AccessFlags::SHADER_WRITE)
                    .old_layout(vk::ImageLayout::UNDEFINED)
                    .new_layout(vk::ImageLayout::GENERAL)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .image(self.ycbcr_rgba_image.image)
                    .subresource_range(vk::ImageSubresourceRange {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        base_mip_level: 0,
                        level_count: 1,
                        base_array_layer: 0,
                        layer_count: 1,
                    });
                self.common.device.cmd_pipeline_barrier(
                    cmdbuf,
                    vk::PipelineStageFlags::TOP_OF_PIPE,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &[ycbcr_out_barrier.build()],
                );

                self.common.device.cmd_bind_pipeline(
                    cmdbuf,
                    vk::PipelineBindPoint::COMPUTE,
                    self.ycbcr_pipeline,
                );
                self.common.device.cmd_bind_descriptor_sets(
                    cmdbuf,
                    vk::PipelineBindPoint::COMPUTE,
                    self.ycbcr_pipeline_layout,
                    0,
                    &[descriptor_guard.ycbcr_descriptor_set()],
                    &[],
                );

                // Push width/height for YCbCr shader (2x u32 = 8 bytes)
                let ycbcr_pc = super::YcbcrPushConstants {
                    width: desc.width,
                    height: desc.height,
                };
                self.common.device.cmd_push_constants(
                    cmdbuf,
                    self.ycbcr_pipeline_layout,
                    vk::ShaderStageFlags::COMPUTE,
                    0,
                    bytemuck::bytes_of(&ycbcr_pc),
                );

                self.common.device.cmd_dispatch(
                    cmdbuf,
                    desc.width.div_ceil(16),
                    desc.height.div_ceil(16),
                    1,
                );

                // Barrier: ycbcr_rgba_image transitions from GENERAL (storage write)
                // to SHADER_READ_ONLY_OPTIMAL (sampled read by film_grade)
                let ycbcr_read_barrier = vk::ImageMemoryBarrier::builder()
                    .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                    .dst_access_mask(vk::AccessFlags::SHADER_READ)
                    .old_layout(vk::ImageLayout::GENERAL)
                    .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .image(self.ycbcr_rgba_image.image)
                    .subresource_range(vk::ImageSubresourceRange {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        base_mip_level: 0,
                        level_count: 1,
                        base_array_layer: 0,
                        layer_count: 1,
                    });
                self.common.device.cmd_pipeline_barrier(
                    cmdbuf,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    &[ycbcr_read_barrier.build()],
                );
            }

            // --- Pass 2: Film grade ---
            let recipe = crate::recipe::get_active_recipe();
            let spec_pipeline = self.get_or_create_specialized_pipeline(
                recipe.log_mode,
                lut.is_some(),
                recipe.tonemap_mode,
                recipe.is_raw,
            )?;
            self.common.device.cmd_bind_pipeline(
                cmdbuf,
                vk::PipelineBindPoint::COMPUTE,
                spec_pipeline,
            );
            self.common.device.cmd_bind_descriptor_sets(
                cmdbuf,
                vk::PipelineBindPoint::COMPUTE,
                self.pipeline_layout,
                0,
                &[descriptor_guard.descriptor_set()],
                &[],
            );

            let time = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|e| format!("Time went backwards: {:?}", e))?
                .as_secs_f32()
                % 1000.0;
            let mut pc = crate::vulkan::gpu_pipeline::GpuPipeline::create_push_constants(
                desc.width,
                desc.height,
                &recipe,
                time,
                lut.is_some(),
            );
            // Pass through the recipe's is_raw so the shader applies the
            // full grading chain when processing RAW data (capture parity).

            if thermal_throttled {
                // Override expensive shader features to bypass loops / heavy ops
                pc.denoise_chroma = 0.0;
                pc.denoise_luma = 0.0;
                pc.chromatic_aberration_amount = 0.0;
                pc.clarity = 0.0;
                pc.sharpening = 0.0;
                pc.grain_amount = 0.0;
            }

            // SAFETY: PushConstants is repr(C) + Pod; pointer is valid and properly aligned.
            let pc_slice = std::slice::from_raw_parts(
                std::ptr::from_ref(&pc).cast::<u8>(),
                size_of::<PushConstants>(),
            );
            self.common.device.cmd_push_constants(
                cmdbuf,
                self.pipeline_layout,
                vk::ShaderStageFlags::COMPUTE,
                0,
                pc_slice,
            );

            // Transition intermediate_image to GENERAL for film grade storage write
            let intermediate_barrier = vk::ImageMemoryBarrier::builder()
                .old_layout(vk::ImageLayout::UNDEFINED)
                .new_layout(vk::ImageLayout::GENERAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(self.intermediate_image.image)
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
                cmdbuf,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                std::slice::from_ref(&intermediate_barrier),
            );

            self.common.device.cmd_dispatch(
                cmdbuf,
                desc.width.div_ceil(8),
                desc.height.div_ceil(8),
                1,
            );

            let barrier2 = vk::ImageMemoryBarrier::builder()
                .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(vk::AccessFlags::TRANSFER_READ)
                .old_layout(vk::ImageLayout::GENERAL)
                .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(self.intermediate_image.image)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                });

            let barrier3 = vk::ImageMemoryBarrier::builder()
                .src_access_mask(vk::AccessFlags::empty())
                .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                .old_layout(vk::ImageLayout::UNDEFINED)
                .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(self.swapchain_images[image_index as usize])
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                });

            self.common.device.cmd_pipeline_barrier(
                cmdbuf,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[barrier2.build(), barrier3.build()],
            );

            let copy_region = vk::ImageCopy::builder()
                .src_subresource(vk::ImageSubresourceLayers {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    mip_level: 0,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .dst_subresource(vk::ImageSubresourceLayers {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    mip_level: 0,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .extent(vk::Extent3D {
                    width: desc.width.min(self.swapchain_extent.width),
                    height: desc.height.min(self.swapchain_extent.height),
                    depth: 1,
                });

            self.common.device.cmd_copy_image(
                cmdbuf,
                self.intermediate_image.image,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                self.swapchain_images[image_index as usize],
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &[copy_region.build()],
            );

            let barrier4 = vk::ImageMemoryBarrier::builder()
                .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                .dst_access_mask(vk::AccessFlags::MEMORY_READ)
                .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                .new_layout(vk::ImageLayout::PRESENT_SRC_KHR)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(self.swapchain_images[image_index as usize])
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                });

            let barrier5 = vk::ImageMemoryBarrier::builder()
                .src_access_mask(vk::AccessFlags::TRANSFER_READ)
                .dst_access_mask(vk::AccessFlags::empty())
                .old_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
                .new_layout(vk::ImageLayout::GENERAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(self.intermediate_image.image)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                });

            self.common.device.cmd_pipeline_barrier(
                cmdbuf,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[barrier4.build(), barrier5.build()],
            );

            self.common
                .device
                .end_command_buffer(cmdbuf)
                .map_err(|e| format!("Failed to end command buffer: {:?}", e))?;

            let wait_semaphores = [self.image_available_semaphores[self.current_frame]];
            let wait_stages = [vk::PipelineStageFlags::TRANSFER];
            let signal_semaphores = [self.render_finished_semaphores[self.current_frame]];

            let cmdbufs = [cmdbuf];
            let submit_info = vk::SubmitInfo::builder()
                .wait_semaphores(&wait_semaphores)
                .wait_dst_stage_mask(&wait_stages)
                .command_buffers(&cmdbufs)
                .signal_semaphores(&signal_semaphores);

            self.common
                .device
                .queue_submit(
                    self.queue,
                    &[submit_info.build()],
                    self.in_flight_fences[self.current_frame],
                )
                .map_err(|e| format!("Vulkan: Failed to submit queue: {:?}", e))?;

            let swapchains = [self.swapchain];
            let image_indices = [image_index];
            let present_info = vk::PresentInfoKHR::builder()
                .wait_semaphores(&signal_semaphores)
                .swapchains(&swapchains)
                .image_indices(&image_indices);

            if let Err(e) = self
                .swapchain_loader
                .queue_present(self.queue, &present_info)
            {
                if e != vk::Result::ERROR_OUT_OF_DATE_KHR
                    && e != vk::Result::SUBOPTIMAL_KHR
                    && e != vk::Result::ERROR_SURFACE_LOST_KHR
                {
                    return Err(format!(
                        "Vulkan: Failed to present swapchain image: {:?}",
                        e
                    ));
                } else {
                    let msg = format!("Vulkan: queue_present returned {:?}", e);
                    let c_msg = std::ffi::CString::new(msg)
                        .expect("log message must not contain null bytes");
                    ndk_sys::__android_log_print(
                        ndk_sys::android_LogPriority::ANDROID_LOG_WARN.0 as _, // WARNING
                        c"RustFilmic".as_ptr(),
                        c_msg.as_ptr(),
                    );
                }
            }

            let committed = descriptor_guard.commit();
            let (ahb_image, ahb_memory, ahb_view) = ahb_guard.commit();

            self.frame_data[self.current_frame] = Some(FrameData {
                descriptor_set: committed.descriptor_set,
                ycbcr_descriptor_set: committed.ycbcr_descriptor_set,
                ahb_view,
                ahb_image,
                ahb_memory,
                film_sim_buffer,
            });

            self.current_frame = (self.current_frame + 1) % MAX_FRAMES_IN_FLIGHT;
            ndk_sys::__android_log_print(
                ndk_sys::android_LogPriority::ANDROID_LOG_ERROR.0 as _,
                c"RustFilmic".as_ptr(),
                c"Frame rendered and presented".as_ptr(),
            );
            Ok(())
        }
    }
}
