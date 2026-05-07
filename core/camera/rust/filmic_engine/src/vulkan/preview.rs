use ash::vk;

const MAX_FRAMES_IN_FLIGHT: usize = 2;

struct FrameData {
    descriptor_set: vk::DescriptorSet,
    ahb_view: vk::ImageView,
    ahb_image: vk::Image,
    ahb_memory: vk::DeviceMemory,
}

pub struct PreviewPipeline {
    device: ash::Device,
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
    descriptor_pool: vk::DescriptorPool,
    command_pool: vk::CommandPool,
    command_buffers: Vec<vk::CommandBuffer>,
    image_available_semaphores: Vec<vk::Semaphore>,
    render_finished_semaphores: Vec<vk::Semaphore>,
    in_flight_fences: Vec<vk::Fence>,
    current_frame: usize,
    queue: vk::Queue,
    ahb_fn: vk::AndroidExternalMemoryAndroidHardwareBufferFn,

    intermediate_image: crate::vulkan::gpu_pipeline::GpuImage2D,
    dummy_lut: crate::vulkan::memory::GpuImage3D,
    lut_sampler: vk::Sampler,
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
    pub fn new(
        entry: &ash::Entry,
        instance: &ash::Instance,
        device: &ash::Device,
        pdevice: vk::PhysicalDevice,
        surface: vk::SurfaceKHR,
        matrix: Vec<f32>,
    ) -> Result<Self, String> {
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
        let ahb_fn = vk::AndroidExternalMemoryAndroidHardwareBufferFn::load(|name| unsafe {
            std::mem::transmute(entry.get_instance_proc_addr(instance.handle(), name.as_ptr()))
        });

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

        let swapchain = unsafe {
            swapchain_loader
                .create_swapchain(&swapchain_create_info, None)
                .map_err(|e| format!("Failed to create swapchain: {:?}", e))?
        };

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
                unsafe { device.create_image_view(&view_info, None) }
                    .map_err(|e| format!("Failed to create image view: {:?}", e))
            })
            .collect();
        let swapchain_image_views = swapchain_image_views?;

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

        let pool_sizes = [
            vk::DescriptorPoolSize::builder()
                .ty(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(MAX_FRAMES_IN_FLIGHT as u32 * 2)
                .build(),
            vk::DescriptorPoolSize::builder()
                .ty(vk::DescriptorType::STORAGE_IMAGE)
                .descriptor_count(MAX_FRAMES_IN_FLIGHT as u32)
                .build(),
            vk::DescriptorPoolSize::builder()
                .ty(vk::DescriptorType::SAMPLER)
                .descriptor_count(MAX_FRAMES_IN_FLIGHT as u32)
                .build(),
        ];

        let pool_info = vk::DescriptorPoolCreateInfo::builder()
            .pool_sizes(&pool_sizes)
            .max_sets(MAX_FRAMES_IN_FLIGHT as u32);
        let descriptor_pool = unsafe {
            device
                .create_descriptor_pool(&pool_info, None)
                .map_err(|e| format!("Failed to create descriptor pool: {:?}", e))?
        };

        let shader_source = crate::vulkan::shader_bindings::film_grade_image::SOURCE;

        let shader_module = crate::vulkan::pipeline::create_compute_shader(device, &shader_source)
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

        let dummy_lut = crate::vulkan::memory::GpuImage3D::new(instance, pdevice, device, 1)
            .map_err(|e| format!("Failed to create dummy LUT: {:?}", e))?;
        let sampler_info = vk::SamplerCreateInfo::builder()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .anisotropy_enable(false)
            .mipmap_mode(vk::SamplerMipmapMode::LINEAR);
        let lut_sampler = unsafe {
            device
                .create_sampler(&sampler_info, None)
                .map_err(|e| format!("Failed to create sampler: {:?}", e))?
        };

        Ok(Self {
            device: device.clone(),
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
            descriptor_pool,
            command_pool,
            command_buffers,
            image_available_semaphores,
            render_finished_semaphores,
            in_flight_fences,
            current_frame: 0,
            queue,
            ahb_fn,

            intermediate_image,
            dummy_lut,
            transform_matrix: matrix,
            current_external_format: 0,
            ycbcr_conversion: vk::SamplerYcbcrConversion::null(),
            ycbcr_sampler: vk::Sampler::null(),
            lut_sampler,
            frame_data: std::array::from_fn(|_| None),
        })
    }

    fn recreate_pipeline(&mut self, external_format: u64) -> Result<(), String> {
        unsafe {
            self.device
                .device_wait_idle()
                .map_err(|e| format!("Failed to wait for device idle: {:?}", e))?;

            // Destroy old resources
            if self.pipeline != vk::Pipeline::null() {
                self.device.destroy_pipeline(self.pipeline, None);
            }
            if self.pipeline_layout != vk::PipelineLayout::null() {
                self.device
                    .destroy_pipeline_layout(self.pipeline_layout, None);
            }
            if self.descriptor_set_layout != vk::DescriptorSetLayout::null() {
                self.device
                    .destroy_descriptor_set_layout(self.descriptor_set_layout, None);
            }
            if self.descriptor_pool != vk::DescriptorPool::null() {
                self.device
                    .destroy_descriptor_pool(self.descriptor_pool, None);
            }
            if self.ycbcr_sampler != vk::Sampler::null() {
                self.device.destroy_sampler(self.ycbcr_sampler, None);
            }
            if self.ycbcr_conversion != vk::SamplerYcbcrConversion::null() {
                self.device
                    .destroy_sampler_ycbcr_conversion(self.ycbcr_conversion, None);
            }

            // Clear cached frame data
            for old_data in self.frame_data.iter_mut().filter_map(|d| d.take()) {
                self.device.destroy_image_view(old_data.ahb_view, None);
                self.device.destroy_image(old_data.ahb_image, None);
                self.device.free_memory(old_data.ahb_memory, None);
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
                    .device
                    .create_sampler(&sampler_info, None)
                    .map_err(|e| format!("Failed to create YCbCr sampler: {:?}", e))?;
            }

            // Recreate DescriptorPool
            let mut pool_sizes = vec![
                vk::DescriptorPoolSize::builder()
                    .ty(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(MAX_FRAMES_IN_FLIGHT as u32)
                    .build(),
                vk::DescriptorPoolSize::builder()
                    .ty(vk::DescriptorType::STORAGE_IMAGE)
                    .descriptor_count(MAX_FRAMES_IN_FLIGHT as u32)
                    .build(),
                vk::DescriptorPoolSize::builder()
                    .ty(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(MAX_FRAMES_IN_FLIGHT as u32)
                    .build(),
                vk::DescriptorPoolSize::builder()
                    .ty(vk::DescriptorType::SAMPLER)
                    .descriptor_count(MAX_FRAMES_IN_FLIGHT as u32)
                    .build(),
            ];

            if external_format != 0 {
                pool_sizes.push(
                    vk::DescriptorPoolSize::builder()
                        .ty(vk::DescriptorType::SAMPLER)
                        .descriptor_count(MAX_FRAMES_IN_FLIGHT as u32)
                        .build(),
                );
            }

            let pool_info = vk::DescriptorPoolCreateInfo::builder()
                .pool_sizes(&pool_sizes)
                .max_sets(MAX_FRAMES_IN_FLIGHT as u32);
            self.descriptor_pool = self
                .device
                .create_descriptor_pool(&pool_info, None)
                .map_err(|e| format!("Failed to create descriptor pool: {:?}", e))?;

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
                .device
                .create_pipeline_layout(&pipeline_layout_info, None)
                .map_err(|e| format!("Failed to create pipeline layout: {:?}", e))?;

            // Recreate Pipeline
            let shader_source =
                crate::vulkan::shader::preprocess_shader(crate::vulkan::shader::WGSL_SOURCE_IMAGE);

            let shader_module =
                crate::vulkan::pipeline::create_compute_shader(&self.device, &shader_source)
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
                .device
                .create_compute_pipelines(vk::PipelineCache::null(), &[pipeline_info.build()], None)
                .map_err(|(_, err)| format!("Failed to create Compute Pipeline: {:?}", err))?[0];

            self.current_external_format = external_format;
        }
        Ok(())
    }

    pub fn render(
        &mut self,
        ahb_ptr: *mut ndk_sys::AHardwareBuffer,
        lut: Option<&crate::vulkan::memory::GpuImage3D>,
        width: u32,
        height: u32,
    ) -> Result<(), String> {
        unsafe {
            self.device
                .wait_for_fences(&[self.in_flight_fences[self.current_frame]], true, u64::MAX)
                .map_err(|e| format!("Failed to wait for fences: {:?}", e))?;

            if let Some(old_data) = self.frame_data[self.current_frame].take() {
                self.device
                    .free_descriptor_sets(self.descriptor_pool, &[old_data.descriptor_set])
                    .map_err(|e| format!("Failed to free descriptor sets: {:?}", e))?;
                self.device.destroy_image_view(old_data.ahb_view, None);
                self.device.destroy_image(old_data.ahb_image, None);
                self.device.free_memory(old_data.ahb_memory, None);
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

            self.device
                .reset_fences(&[self.in_flight_fences[self.current_frame]])
                .map_err(|e| format!("Failed to reset fences: {:?}", e))?;

            let mut format_props = vk::AndroidHardwareBufferFormatPropertiesANDROID::default();
            let mut ahb_props = vk::AndroidHardwareBufferPropertiesANDROID::builder()
                .push_next(&mut format_props)
                .build();
            let result = (self.ahb_fn.get_android_hardware_buffer_properties_android)(
                self.device.handle(),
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
                .device
                .allocate_memory(&alloc_info, None)
                .map_err(|e| format!("Failed to allocate memory: {:?}", e))?;
            self.device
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
                .device
                .create_image_view(&view_info, None)
                .map_err(|e| format!("Failed to create image view: {:?}", e))?;

            let layouts = [self.descriptor_set_layout];
            let alloc_info = vk::DescriptorSetAllocateInfo::builder()
                .descriptor_pool(self.descriptor_pool)
                .set_layouts(&layouts);
            let descriptor_set = self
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
                self.dummy_lut.view
            };
            let lut_image_info = [vk::DescriptorImageInfo::builder()
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .image_view(lut_view)
                .build()];

            let sampler_info = [vk::DescriptorImageInfo::builder()
                .sampler(self.lut_sampler)
                .build()];

            let write_descriptor_sets = [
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
                    .image_info(&lut_image_info)
                    .build(),
                vk::WriteDescriptorSet::builder()
                    .dst_set(descriptor_set)
                    .dst_binding(crate::vulkan::shader_bindings::film_grade_image::LUT_SAMP)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .image_info(&sampler_info)
                    .build(),
            ];
            self.device
                .update_descriptor_sets(&write_descriptor_sets, &[]);

            let command_buffer = self.command_buffers[self.current_frame];
            self.device
                .reset_command_buffer(command_buffer, vk::CommandBufferResetFlags::empty())
                .map_err(|e| format!("Failed to reset command buffer: {:?}", e))?;

            let begin_info = vk::CommandBufferBeginInfo::builder()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
            self.device
                .begin_command_buffer(command_buffer, &begin_info)
                .map_err(|e| format!("Failed to begin command buffer: {:?}", e))?;

            let image_barriers = [
                vk::ImageMemoryBarrier::builder()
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
                    })
                    .src_access_mask(vk::AccessFlags::empty())
                    .dst_access_mask(vk::AccessFlags::SHADER_READ)
                    .build(),
                vk::ImageMemoryBarrier::builder()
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
                    .dst_access_mask(vk::AccessFlags::SHADER_WRITE)
                    .build(),
            ];

            self.device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &image_barriers,
            );

            self.device.cmd_bind_pipeline(
                command_buffer,
                vk::PipelineBindPoint::COMPUTE,
                self.pipeline,
            );
            self.device.cmd_bind_descriptor_sets(
                command_buffer,
                vk::PipelineBindPoint::COMPUTE,
                self.pipeline_layout,
                0,
                &[descriptor_set],
                &[],
            );

            let recipe = crate::recipe::get_active_recipe();
            let time = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|e| format!("Time went backwards: {:?}", e))?
                .as_secs_f32();
            let mut push_constants =
                crate::vulkan::gpu_pipeline::GpuPipeline::create_push_constants(
                    width, height, &recipe, time,
                );
            push_constants.transform_matrix = self.transform_matrix.clone().try_into().unwrap();

            let push_constants_ptr =
                std::ptr::from_ref::<PushConstants>(&push_constants).cast::<u8>();
            let push_constants_slice = std::slice::from_raw_parts(
                push_constants_ptr,
                std::mem::size_of::<PushConstants>(),
            );

            self.device.cmd_push_constants(
                command_buffer,
                self.pipeline_layout,
                vk::ShaderStageFlags::COMPUTE,
                0,
                push_constants_slice,
            );

            let group_count_x = (width + 7) / 8;
            let group_count_y = (height + 7) / 8;
            self.device
                .cmd_dispatch(command_buffer, group_count_x, group_count_y, 1);

            // Transition Intermediate Image to TRANSFER_SRC
            let barrier1 = vk::ImageMemoryBarrier::builder()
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
                })
                .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                .dst_access_mask(vk::AccessFlags::TRANSFER_READ);

            // Transition Swapchain Image to TRANSFER_DST
            let barrier2 = vk::ImageMemoryBarrier::builder()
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
                })
                .src_access_mask(vk::AccessFlags::empty())
                .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE);

            let barriers = [barrier1.build(), barrier2.build()];

            self.device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &barriers,
            );

            // Copy from Intermediate to Swapchain
            let copy_region = vk::ImageCopy::builder()
                .src_subresource(vk::ImageSubresourceLayers {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    mip_level: 0,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .src_offset(vk::Offset3D { x: 0, y: 0, z: 0 })
                .dst_subresource(vk::ImageSubresourceLayers {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    mip_level: 0,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .dst_offset(vk::Offset3D { x: 0, y: 0, z: 0 })
                .extent(vk::Extent3D {
                    width,
                    height,
                    depth: 1,
                });

            self.device.cmd_copy_image(
                command_buffer,
                self.intermediate_image.image,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                self.swapchain_images[image_index as usize],
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                std::slice::from_ref(&copy_region),
            );

            // Transition Swapchain Image to PRESENT_SRC_KHR
            let present_barrier = [vk::ImageMemoryBarrier::builder()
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
                })
                .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                .dst_access_mask(vk::AccessFlags::empty())
                .build()];

            self.device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &present_barrier,
            );

            self.device
                .end_command_buffer(command_buffer)
                .map_err(|e| format!("Failed to end command buffer: {:?}", e))?;

            let wait_semaphores = [self.image_available_semaphores[self.current_frame]];
            let wait_stages = [vk::PipelineStageFlags::COMPUTE_SHADER];
            let signal_semaphores = [self.render_finished_semaphores[self.current_frame]];
            let command_buffers = [command_buffer];

            let submit_infos = [vk::SubmitInfo::builder()
                .wait_semaphores(&wait_semaphores)
                .wait_dst_stage_mask(&wait_stages)
                .command_buffers(&command_buffers)
                .signal_semaphores(&signal_semaphores)
                .build()];

            self.device
                .queue_submit(
                    self.queue,
                    &submit_infos,
                    self.in_flight_fences[self.current_frame],
                )
                .map_err(|e| format!("Failed to submit queue: {:?}", e))?;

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
            let _ = self.device.device_wait_idle();

            for old_data in self.frame_data.iter_mut().filter_map(|d| d.take()) {
                let _ = self
                    .device
                    .free_descriptor_sets(self.descriptor_pool, &[old_data.descriptor_set]);
                self.device.destroy_image_view(old_data.ahb_view, None);
                self.device.destroy_image(old_data.ahb_image, None);
                self.device.free_memory(old_data.ahb_memory, None);
            }

            self.device.destroy_sampler(self.lut_sampler, None);
            self.dummy_lut.destroy(&self.device);
            self.intermediate_image.destroy(&self.device);
            for &fence in &self.in_flight_fences {
                self.device.destroy_fence(fence, None);
            }
            for &sem in &self.image_available_semaphores {
                self.device.destroy_semaphore(sem, None);
            }
            for &sem in &self.render_finished_semaphores {
                self.device.destroy_semaphore(sem, None);
            }
            self.device.destroy_command_pool(self.command_pool, None);
            self.device
                .destroy_descriptor_pool(self.descriptor_pool, None);
            self.device
                .destroy_descriptor_set_layout(self.descriptor_set_layout, None);
            self.device.destroy_pipeline(self.pipeline, None);
            self.device
                .destroy_pipeline_layout(self.pipeline_layout, None);
            for &view in &self.swapchain_image_views {
                self.device.destroy_image_view(view, None);
            }
            self.swapchain_loader
                .destroy_swapchain(self.swapchain, None);
        }
    }
}
