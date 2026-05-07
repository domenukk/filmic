use ash::{Device, vk};

const MAX_FRAMES_IN_FLIGHT: usize = 2;

struct FrameData {
    descriptor_set: vk::DescriptorSet,
    ahb_view: vk::ImageView,
    ahb_image: vk::Image,
    ahb_memory: vk::DeviceMemory,
}

pub struct SwapchainBundle {
    pub swapchain: vk::SwapchainKHR,
    pub loader: ash::extensions::khr::Swapchain,
    pub surface_format: vk::SurfaceFormatKHR,
    pub extent: vk::Extent2D,
    pub ahb_fn: vk::AndroidExternalMemoryAndroidHardwareBufferFn,
}

impl std::fmt::Debug for SwapchainBundle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SwapchainBundle")
            .field("swapchain", &self.swapchain)
            .field("surface_format", &self.surface_format)
            .field("extent", &self.extent)
            .finish()
    }
}

pub struct PreviewPipeline {
    pub common: crate::vulkan::common::VulkanCommon,
    instance: ash::Instance,
    pdevice: vk::PhysicalDevice,

    swapchain_loader: ash::extensions::khr::Swapchain,
    swapchain: vk::SwapchainKHR,
    swapchain_images: Vec<vk::Image>,
    swapchain_image_views: Vec<vk::ImageView>,
    swapchain_extent: vk::Extent2D,
    pipeline_layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    descriptor_set_layout: vk::DescriptorSetLayout,
    command_pool: vk::CommandPool,
    command_buffers: Vec<vk::CommandBuffer>,
    image_available_semaphores: Vec<vk::Semaphore>,
    render_finished_semaphores: Vec<vk::Semaphore>,
    in_flight_fences: Vec<vk::Fence>,
    current_frame: usize,
    queue: vk::Queue,
    ahb_fn: vk::AndroidExternalMemoryAndroidHardwareBufferFn,

    intermediate_image: crate::vulkan::gpu_pipeline::GpuImage2D,
    frame_data: [Option<FrameData>; MAX_FRAMES_IN_FLIGHT],
    transform_matrix: Vec<f32>,
    current_external_format: u64,
    ycbcr_conversion: vk::SamplerYcbcrConversion,
    ycbcr_sampler: vk::Sampler,
}

impl std::fmt::Debug for PreviewPipeline {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreviewPipeline")
            .field("pdevice", &self.pdevice)
            .field("swapchain_extent", &self.swapchain_extent)
            .field("current_frame", &self.current_frame)
            .finish()
    }
}

use crate::vulkan::pipeline::PushConstants;

impl PreviewPipeline {
    fn create_swapchain(
        entry: &ash::Entry,
        instance: &ash::Instance,
        device: &ash::Device,
        pdevice: vk::PhysicalDevice,
        surface: vk::SurfaceKHR,
    ) -> Result<SwapchainBundle, String> {
        let surface_loader = ash::extensions::khr::Surface::new(entry, instance);
        let swapchain_support =
            crate::vulkan::swapchain::query_swapchain_support(&surface_loader, surface, pdevice)?;

        let surface_format = swapchain_support
            .formats
            .iter()
            .find(|f| f.format == vk::Format::R8G8B8A8_UNORM)
            .copied()
            .unwrap_or(swapchain_support.formats[0]);
        let extent = swapchain_support.capabilities.current_extent;

        let swapchain_loader = ash::extensions::khr::Swapchain::new(instance, device);

        let swapchain_create_info = vk::SwapchainCreateInfoKHR::builder()
            .surface(surface)
            .min_image_count(swapchain_support.capabilities.min_image_count + 1)
            .image_format(surface_format.format)
            .image_color_space(surface_format.color_space)
            .image_extent(extent)
            .image_array_layers(1)
            .image_usage(vk::ImageUsageFlags::TRANSFER_DST)
            .pre_transform(swapchain_support.capabilities.current_transform)
            .composite_alpha(vk::CompositeAlphaFlagsKHR::OPAQUE)
            .present_mode(vk::PresentModeKHR::FIFO)
            .clipped(true);

        // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
        let swapchain = unsafe {
            swapchain_loader
                .create_swapchain(&swapchain_create_info, None)
                .map_err(|e| format!("Failed to create swapchain: {:?}", e))?
        };

        let ahb_fn = vk::AndroidExternalMemoryAndroidHardwareBufferFn::load(|name| unsafe {
            std::mem::transmute(entry.get_instance_proc_addr(instance.handle(), name.as_ptr()))
        });

        Ok(SwapchainBundle {
            swapchain,
            loader: swapchain_loader,
            surface_format,
            extent,
            ahb_fn,
        })
    }

    fn create_image_views(
        device: &Device,
        swapchain_loader: &ash::extensions::khr::Swapchain,
        swapchain: vk::SwapchainKHR,
        surface_format: vk::SurfaceFormatKHR,
    ) -> Result<(Vec<vk::Image>, Vec<vk::ImageView>), String> {
        let swapchain_images = unsafe {
            swapchain_loader
                .get_swapchain_images(swapchain)
                .map_err(|e| format!("Failed to get swapchain images: {:?}", e))?
        };

        let swapchain_image_views: Result<Vec<vk::ImageView>, String> = swapchain_images
            .iter()
            .map(|&image| {
                let view_info = vk::ImageViewCreateInfo::builder()
                    .image(image)
                    .view_type(vk::ImageViewType::TYPE_2D)
                    .format(surface_format.format)
                    .subresource_range(vk::ImageSubresourceRange {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        base_mip_level: 0,
                        level_count: 1,
                        base_array_layer: 0,
                        layer_count: 1,
                    });
                // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
                unsafe { device.create_image_view(&view_info, None) }
                    .map_err(|e| format!("Failed to create image view: {:?}", e))
            })
            .collect();
        let swapchain_image_views = swapchain_image_views?;

        Ok((swapchain_images, swapchain_image_views))
    }

    pub fn new(
        entry: &ash::Entry,
        instance: &ash::Instance,
        device: &ash::Device,
        pdevice: vk::PhysicalDevice,
        surface: vk::SurfaceKHR,
        matrix: Vec<f32>,
    ) -> Result<Self, String> {
        let common = crate::vulkan::common::VulkanCommon::new(instance, pdevice, device)?;

        let SwapchainBundle {
            swapchain,
            loader: swapchain_loader,
            surface_format,
            extent,
            ahb_fn,
        } = Self::create_swapchain(entry, instance, device, pdevice, surface)?;

        let (swapchain_images, swapchain_image_views) =
            Self::create_image_views(device, &swapchain_loader, swapchain, surface_format)?;

        let intermediate_image = crate::vulkan::gpu_pipeline::GpuImage2D::new(
            instance,
            pdevice,
            device,
            extent.width,
            extent.height,
            vk::Format::R8G8B8A8_UNORM,
            vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::TRANSFER_SRC,
        )?;

        let descriptor_set_layout_bindings = [
            vk::DescriptorSetLayoutBinding::builder()
                .binding(crate::vulkan::shader_bindings::film_grade_image::INPUT_TEX)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
                .build(),
            vk::DescriptorSetLayoutBinding::builder()
                .binding(crate::vulkan::shader_bindings::film_grade_image::OUTPUT_TEX)
                .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
                .build(),
            vk::DescriptorSetLayoutBinding::builder()
                .binding(crate::vulkan::shader_bindings::film_grade_image::LUT_TEX)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
                .build(),
            vk::DescriptorSetLayoutBinding::builder()
                .binding(crate::vulkan::shader_bindings::film_grade_image::LUT_SAMP)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
                .build(),
        ];

        let descriptor_set_layout_info =
            vk::DescriptorSetLayoutCreateInfo::builder().bindings(&descriptor_set_layout_bindings);
        let descriptor_set_layout = unsafe {
            device
                .create_descriptor_set_layout(&descriptor_set_layout_info, None)
                .map_err(|e| format!("Failed to create descriptor set layout: {:?}", e))?
        };

        let shader_source = crate::vulkan::shader_bindings::film_grade_image::SOURCE;

        let shader_module = crate::vulkan::pipeline::create_compute_shader(device, shader_source)
            .map_err(|e| format!("Failed to create compute shader: {:?}", e))?;

        let push_constant_ranges = [vk::PushConstantRange::builder()
            .stage_flags(vk::ShaderStageFlags::COMPUTE)
            .offset(0)
            .size(std::mem::size_of::<PushConstants>() as u32)
            .build()];

        let layouts = [descriptor_set_layout];
        let pipeline_layout_info = vk::PipelineLayoutCreateInfo::builder()
            .set_layouts(&layouts)
            .push_constant_ranges(&push_constant_ranges);
        let pipeline_layout = unsafe {
            device
                .create_pipeline_layout(&pipeline_layout_info, None)
                .map_err(|e| format!("Failed to create pipeline layout: {:?}", e))?
        };

        let main_name = c"main";
        let shader_stage_info = vk::PipelineShaderStageCreateInfo::builder()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(shader_module.module())
            .name(main_name);

        let pipeline_info = vk::ComputePipelineCreateInfo::builder()
            .stage(shader_stage_info.build())
            .layout(pipeline_layout);

        let pipeline = unsafe {
            device
                .create_compute_pipelines(vk::PipelineCache::null(), &[pipeline_info.build()], None)
                .map_err(|e| format!("Failed to create compute pipelines: {:?}", e))?[0]
        };

        let queue_family_index = 0;
        let queue = unsafe { device.get_device_queue(queue_family_index, 0) };

        let pool_info = vk::CommandPoolCreateInfo::builder()
            .queue_family_index(queue_family_index)
            .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
        let command_pool = unsafe {
            device
                .create_command_pool(&pool_info, None)
                .map_err(|e| format!("Failed to create command pool: {:?}", e))?
        };

        let alloc_info = vk::CommandBufferAllocateInfo::builder()
            .command_pool(command_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(MAX_FRAMES_IN_FLIGHT as u32);
        let command_buffers = unsafe {
            device
                .allocate_command_buffers(&alloc_info)
                .map_err(|e| format!("Failed to allocate command buffers: {:?}", e))?
        };

        let mut image_available_semaphores = vec![];
        let mut render_finished_semaphores = vec![];
        let mut in_flight_fences = vec![];

        let semaphore_info = vk::SemaphoreCreateInfo::builder();
        let fence_info = vk::FenceCreateInfo::builder().flags(vk::FenceCreateFlags::SIGNALED);

        for _ in 0..MAX_FRAMES_IN_FLIGHT {
            image_available_semaphores.push(unsafe {
                device
                    .create_semaphore(&semaphore_info, None)
                    .map_err(|e| format!("Failed to create semaphore: {:?}", e))?
            });
            render_finished_semaphores.push(unsafe {
                device
                    .create_semaphore(&semaphore_info, None)
                    .map_err(|e| format!("Failed to create semaphore: {:?}", e))?
            });
            in_flight_fences.push(unsafe {
                device
                    .create_fence(&fence_info, None)
                    .map_err(|e| format!("Failed to create fence: {:?}", e))?
            });
        }

        Ok(Self {
            common,
            instance: instance.clone(),
            pdevice,
            swapchain_loader,
            swapchain,
            swapchain_images,
            swapchain_image_views,
            swapchain_extent: extent,
            pipeline_layout,
            pipeline,
            descriptor_set_layout,
            command_pool,
            command_buffers,
            image_available_semaphores,
            render_finished_semaphores,
            in_flight_fences,
            current_frame: 0,
            queue,
            ahb_fn,

            intermediate_image,
            transform_matrix: matrix,
            current_external_format: 0,
            ycbcr_conversion: vk::SamplerYcbcrConversion::null(),
            ycbcr_sampler: vk::Sampler::null(),
            frame_data: std::array::from_fn(|_| None),
        })
    }

    fn recreate_pipeline(&mut self, external_format: u64) -> Result<(), String> {
        unsafe {
            self.common
                .device
                .device_wait_idle()
                .map_err(|e| format!("Failed to wait for device idle: {:?}", e))?;

            // Destroy old resources
            if self.pipeline != vk::Pipeline::null() {
                self.common.device.destroy_pipeline(self.pipeline, None);
            }
            if self.pipeline_layout != vk::PipelineLayout::null() {
                self.common
                    .device
                    .destroy_pipeline_layout(self.pipeline_layout, None);
            }
            if self.descriptor_set_layout != vk::DescriptorSetLayout::null() {
                self.common
                    .device
                    .destroy_descriptor_set_layout(self.descriptor_set_layout, None);
            }
            if self.ycbcr_sampler != vk::Sampler::null() {
                self.common.device.destroy_sampler(self.ycbcr_sampler, None);
            }
            if self.ycbcr_conversion != vk::SamplerYcbcrConversion::null() {
                self.common
                    .device
                    .destroy_sampler_ycbcr_conversion(self.ycbcr_conversion, None);
            }

            // Clear cached frame data
            for old_data in self.frame_data.iter_mut().filter_map(|d| d.take()) {
                self.common
                    .device
                    .destroy_image_view(old_data.ahb_view, None);
                self.common.device.destroy_image(old_data.ahb_image, None);
                self.common.device.free_memory(old_data.ahb_memory, None);
            }

            // Create new resources if needed
            if external_format != 0 {
                let mut conversion_info = vk::SamplerYcbcrConversionCreateInfo::builder()
                    .format(vk::Format::UNDEFINED)
                    .ycbcr_model(vk::SamplerYcbcrModelConversion::YCBCR_601)
                    .ycbcr_range(vk::SamplerYcbcrRange::ITU_NARROW)
                    .chroma_filter(vk::Filter::LINEAR)
                    .x_chroma_offset(vk::ChromaLocation::MIDPOINT)
                    .y_chroma_offset(vk::ChromaLocation::MIDPOINT)
                    .force_explicit_reconstruction(false);

                let mut external_format_info =
                    vk::ExternalFormatANDROID::builder().external_format(external_format);
                conversion_info = conversion_info.push_next(&mut external_format_info);

                self.ycbcr_conversion = self
                    .common
                    .device
                    .create_sampler_ycbcr_conversion(&conversion_info, None)
                    .map_err(|e| format!("Failed to create YCbCr conversion: {:?}", e))?;

                let mut sampler_info = vk::SamplerCreateInfo::builder()
                    .mag_filter(vk::Filter::LINEAR)
                    .min_filter(vk::Filter::LINEAR)
                    .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE);

                let mut conversion_holder =
                    vk::SamplerYcbcrConversionInfo::builder().conversion(self.ycbcr_conversion);
                sampler_info = sampler_info.push_next(&mut conversion_holder);

                self.ycbcr_sampler = self
                    .common
                    .device
                    .create_sampler(&sampler_info, None)
                    .map_err(|e| format!("Failed to create YCbCr sampler: {:?}", e))?;
            }

            // Recreate DescriptorSetLayout
            let immutable_samplers = [self.ycbcr_sampler];
            let mut bindings = vec![
                vk::DescriptorSetLayoutBinding::builder()
                    .binding(crate::vulkan::shader_bindings::film_grade_image::INPUT_TEX)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
                    .build(),
                vk::DescriptorSetLayoutBinding::builder()
                    .binding(crate::vulkan::shader_bindings::film_grade_image::OUTPUT_TEX)
                    .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
                    .build(),
                vk::DescriptorSetLayoutBinding::builder()
                    .binding(crate::vulkan::shader_bindings::film_grade_image::LUT_TEX)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
                    .build(),
                vk::DescriptorSetLayoutBinding::builder()
                    .binding(crate::vulkan::shader_bindings::film_grade_image::LUT_SAMP)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
                    .build(),
            ];

            if external_format != 0 {
                let mut b4 = vk::DescriptorSetLayoutBinding::builder()
                    .binding(4)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
                    .build();
                b4.p_immutable_samplers = immutable_samplers.as_ptr();
                bindings.push(b4);
            }

            let layout_info = vk::DescriptorSetLayoutCreateInfo::builder().bindings(&bindings);
            self.descriptor_set_layout = self
                .common
                .device
                .create_descriptor_set_layout(&layout_info, None)
                .map_err(|e| format!("Failed to create descriptor set layout: {:?}", e))?;

            // Recreate PipelineLayout
            let push_constant_ranges = [vk::PushConstantRange::builder()
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
                .offset(0)
                .size(std::mem::size_of::<crate::vulkan::pipeline::PushConstants>() as u32)
                .build()];

            let layouts = [self.descriptor_set_layout];
            let pipeline_layout_info = vk::PipelineLayoutCreateInfo::builder()
                .set_layouts(&layouts)
                .push_constant_ranges(&push_constant_ranges);
            self.pipeline_layout = self
                .common
                .device
                .create_pipeline_layout(&pipeline_layout_info, None)
                .map_err(|e| format!("Failed to create pipeline layout: {:?}", e))?;

            // Recreate Pipeline
            let shader_module = crate::vulkan::pipeline::create_compute_shader(
                &self.common.device,
                crate::vulkan::shader_bindings::film_grade_image::SOURCE,
            )
            .map_err(|e| format!("Failed to create shader module: {:?}", e))?;

            let main_name = std::ffi::CString::new("main").unwrap();
            let shader_stage_info = vk::PipelineShaderStageCreateInfo::builder()
                .stage(vk::ShaderStageFlags::COMPUTE)
                .module(shader_module.module())
                .name(&main_name);

            let pipeline_info = vk::ComputePipelineCreateInfo::builder()
                .stage(shader_stage_info.build())
                .layout(self.pipeline_layout);

            self.pipeline = self
                .common
                .device
                .create_compute_pipelines(vk::PipelineCache::null(), &[pipeline_info.build()], None)
                .map_err(|e| format!("Failed to create Compute Pipeline: {:?}", e))?[0];

            self.current_external_format = external_format;
        }
        Ok(())
    }

    /// Renders a preview frame.
    ///
    /// # Safety
    /// `ahb_ptr` must be a valid pointer to an AHardwareBuffer.
    pub unsafe fn render(
        &mut self,
        ahb_ptr: *mut ndk_sys::AHardwareBuffer,
        lut: Option<&crate::vulkan::memory::GpuImage3D>,
        _width: u32,
        _height: u32,
    ) -> Result<(), String> {
        unsafe {
            self.common
                .device
                .wait_for_fences(&[self.in_flight_fences[self.current_frame]], true, u64::MAX)
                .map_err(|e| format!("Failed to wait for fences: {:?}", e))?;

            if let Some(old_data) = self.frame_data[self.current_frame].take() {
                self.common
                    .device
                    .free_descriptor_sets(self.common.descriptor_pool, &[old_data.descriptor_set])
                    .map_err(|e| format!("Failed to free descriptor sets: {:?}", e))?;
                self.common
                    .device
                    .destroy_image_view(old_data.ahb_view, None);
                self.common.device.destroy_image(old_data.ahb_image, None);
                self.common.device.free_memory(old_data.ahb_memory, None);
            }

            let (image_index, _is_suboptimal) = match self.swapchain_loader.acquire_next_image(
                self.swapchain,
                u64::MAX,
                self.image_available_semaphores[self.current_frame],
                vk::Fence::null(),
            ) {
                Ok(result) => result,
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => return Ok(()),
                Err(e) => {
                    return Err(format!(
                        "Vulkan: Failed to acquire swapchain image: {:?}",
                        e
                    ));
                }
            };

            self.common
                .device
                .reset_fences(&[self.in_flight_fences[self.current_frame]])
                .map_err(|e| format!("Failed to reset fences: {:?}", e))?;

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

            let external_format = format_props.external_format;
            if external_format != self.current_external_format {
                self.recreate_pipeline(external_format)?;
            }

            let mut desc = std::mem::MaybeUninit::uninit();
            ndk_sys::AHardwareBuffer_describe(ahb_ptr, desc.as_mut_ptr());
            let desc = desc.assume_init();

            let mut external_memory_info = vk::ExternalMemoryImageCreateInfo::builder()
                .handle_types(vk::ExternalMemoryHandleTypeFlags::ANDROID_HARDWARE_BUFFER_ANDROID);

            let mut external_format_info =
                vk::ExternalFormatANDROID::builder().external_format(format_props.external_format);

            let image_create_info = vk::ImageCreateInfo::builder()
                .image_type(vk::ImageType::TYPE_2D)
                .format(vk::Format::UNDEFINED)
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
                .push_next(&mut external_format_info)
                .push_next(&mut external_memory_info);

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
            self.common
                .device
                .bind_image_memory(ahb_image, ahb_memory, 0)
                .map_err(|e| format!("Failed to bind image memory: {:?}", e))?;

            let view_info = vk::ImageViewCreateInfo::builder()
                .image(ahb_image)
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(vk::Format::R8G8B8A8_UNORM)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                });
            let ahb_view = self
                .common
                .device
                .create_image_view(&view_info, None)
                .map_err(|e| format!("Failed to create image view: {:?}", e))?;

            let layouts = [self.descriptor_set_layout];
            let alloc_info = vk::DescriptorSetAllocateInfo::builder()
                .descriptor_pool(self.common.descriptor_pool)
                .set_layouts(&layouts);
            let descriptor_set = self
                .common
                .device
                .allocate_descriptor_sets(&alloc_info)
                .map_err(|e| format!("Failed to allocate descriptor sets: {:?}", e))?[0];

            let mut input_image_info_builder = vk::DescriptorImageInfo::builder()
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .image_view(ahb_view);

            if self.ycbcr_sampler != vk::Sampler::null() {
                input_image_info_builder = input_image_info_builder.sampler(self.ycbcr_sampler);
            }

            let input_image_info = [input_image_info_builder.build()];

            let output_image_info = [vk::DescriptorImageInfo::builder()
                .image_layout(vk::ImageLayout::GENERAL)
                .image_view(self.intermediate_image.view)
                .build()];

            let lut_view = if let Some(l) = lut {
                l.view
            } else {
                self.common.dummy_lut.view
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
                    .dst_set(descriptor_set)
                    .dst_binding(crate::vulkan::shader_bindings::film_grade_image::INPUT_TEX)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&input_image_info)
                    .build(),
                vk::WriteDescriptorSet::builder()
                    .dst_set(descriptor_set)
                    .dst_binding(crate::vulkan::shader_bindings::film_grade_image::OUTPUT_TEX)
                    .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                    .image_info(&output_image_info)
                    .build(),
                vk::WriteDescriptorSet::builder()
                    .dst_set(descriptor_set)
                    .dst_binding(crate::vulkan::shader_bindings::film_grade_image::LUT_TEX)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&lut_info)
                    .build(),
                vk::WriteDescriptorSet::builder()
                    .dst_set(descriptor_set)
                    .dst_binding(crate::vulkan::shader_bindings::film_grade_image::LUT_SAMP)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .image_info(&samp_info)
                    .build(),
            ];

            if self.current_external_format != 0 {
                let ext_info = [vk::DescriptorImageInfo::builder()
                    .sampler(self.ycbcr_sampler)
                    .build()];
                writes.push(
                    vk::WriteDescriptorSet::builder()
                        .dst_set(descriptor_set)
                        .dst_binding(4)
                        .descriptor_type(vk::DescriptorType::SAMPLER)
                        .image_info(&ext_info)
                        .build(),
                );
            }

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

            self.common.device.cmd_bind_pipeline(
                cmdbuf,
                vk::PipelineBindPoint::COMPUTE,
                self.pipeline,
            );
            self.common.device.cmd_bind_descriptor_sets(
                cmdbuf,
                vk::PipelineBindPoint::COMPUTE,
                self.pipeline_layout,
                0,
                &[descriptor_set],
                &[],
            );

            let pc = crate::vulkan::pipeline::PushConstants {
                width: desc.width as f32,
                height: desc.height as f32,
                curves_midpoint: 0.5,
                vignette_amount: 0.2,
                grain_amount: 0.1,
                light_leak_intensity: 0.0,
                hdr_intensity: 0.0,
                peaking_sensitivity: 0.0,
                peaking_color: 0,
                zebra_stripes_enabled: 0,
                time: 0.0,
                shadow_lift: 0.0,
                highlight_rolloff: 0.0,
                exposure_compensation: 0.0,
                temperature: 5000.0,
                tint: 0.0,
                saturation: 1.0,
                contrast: 1.0,
                clarity: 0.0,
                sharpening: 0.0,
                denoise_chroma: 0.0,
                denoise_luma: 0.0,
                halation_amount: 0.0,
                grain_roughness: 0.5,
                grain_color_correlation: 0.5,
                transform_matrix: [
                    self.transform_matrix[0],
                    self.transform_matrix[1],
                    self.transform_matrix[2],
                    self.transform_matrix[3],
                    self.transform_matrix[4],
                    self.transform_matrix[5],
                    self.transform_matrix[6],
                    self.transform_matrix[7],
                    self.transform_matrix[8],
                    self.transform_matrix[9],
                    self.transform_matrix[10],
                    self.transform_matrix[11],
                    self.transform_matrix[12],
                    self.transform_matrix[13],
                    self.transform_matrix[14],
                    self.transform_matrix[15],
                ],
            };

            let pc_slice = std::slice::from_raw_parts(
                std::ptr::from_ref(&pc).cast::<u8>(),
                std::mem::size_of::<crate::vulkan::pipeline::PushConstants>(),
            );
            self.common.device.cmd_push_constants(
                cmdbuf,
                self.pipeline_layout,
                vk::ShaderStageFlags::COMPUTE,
                0,
                pc_slice,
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
            let wait_stages = [vk::PipelineStageFlags::COMPUTE_SHADER];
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
                if e != vk::Result::ERROR_OUT_OF_DATE_KHR && e != vk::Result::SUBOPTIMAL_KHR {
                    return Err(format!(
                        "Vulkan: Failed to present swapchain image: {:?}",
                        e
                    ));
                }
            }

            self.frame_data[self.current_frame] = Some(FrameData {
                descriptor_set,
                ahb_view,
                ahb_image,
                ahb_memory,
            });

            self.current_frame = (self.current_frame + 1) % MAX_FRAMES_IN_FLIGHT;
            ndk_sys::__android_log_print(
                6,
                std::ffi::CString::new("RustFilmic").unwrap().as_ptr(),
                std::ffi::CString::new("Frame rendered and presented")
                    .unwrap()
                    .as_ptr(),
            );
            Ok(())
        }
    }
}

impl Drop for PreviewPipeline {
    fn drop(&mut self) {
        unsafe {
            let _ = self.common.device.device_wait_idle();

            for old_data in self.frame_data.iter_mut().filter_map(|d| d.take()) {
                let _ = self
                    .common
                    .device
                    .free_descriptor_sets(self.common.descriptor_pool, &[old_data.descriptor_set]);
                self.common
                    .device
                    .destroy_image_view(old_data.ahb_view, None);
                self.common.device.destroy_image(old_data.ahb_image, None);
                self.common.device.free_memory(old_data.ahb_memory, None);
            }

            self.intermediate_image.destroy(&self.common.device);
            for &fence in &self.in_flight_fences {
                self.common.device.destroy_fence(fence, None);
            }
            for &sem in &self.image_available_semaphores {
                self.common.device.destroy_semaphore(sem, None);
            }
            for &sem in &self.render_finished_semaphores {
                self.common.device.destroy_semaphore(sem, None);
            }
            self.common
                .device
                .destroy_command_pool(self.command_pool, None);
            self.common
                .device
                .destroy_descriptor_set_layout(self.descriptor_set_layout, None);
            self.common.device.destroy_pipeline(self.pipeline, None);
            self.common
                .device
                .destroy_pipeline_layout(self.pipeline_layout, None);
            for &view in &self.swapchain_image_views {
                self.common.device.destroy_image_view(view, None);
            }
            self.swapchain_loader
                .destroy_swapchain(self.swapchain, None);

            self.common.destroy();
        }
    }
}
