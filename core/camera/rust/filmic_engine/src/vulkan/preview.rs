use ash::{Device, vk};

const MAX_FRAMES_IN_FLIGHT: usize = 2;

struct FrameData {
    descriptor_set: vk::DescriptorSet,
    ycbcr_descriptor_set: vk::DescriptorSet,
    ahb_view: vk::ImageView,
    ahb_image: vk::Image,
    ahb_memory: vk::DeviceMemory,
    film_sim_buffer: crate::vulkan::memory::GpuBuffer,
}

/// Holds descriptor sets that have been successfully committed from a
/// [`DescriptorSetGuard`]. The sets are safe to use for GPU work and can be
/// stored in long-lived frame data.
struct CommittedDescriptorSets {
    descriptor_set: vk::DescriptorSet,
    ycbcr_descriptor_set: vk::DescriptorSet,
}

/// RAII guard that owns freshly-allocated descriptor sets.
///
/// Descriptor set handles are accessible through [`Self::descriptor_set`] and
/// [`Self::ycbcr_descriptor_set`] for recording commands, but the sets are
/// only transferred to long-lived storage via [`Self::commit`]. If the guard
/// is dropped without committing (e.g. because of an early `?` return), the
/// sets are freed back to the pool automatically.
///
/// Note: `vk::DescriptorSet` is `Copy` so the borrow checker cannot prevent
/// handle copies escaping. The guard makes ownership semantics *explicit*
/// rather than relying on ad-hoc local variables.
struct DescriptorSetGuard<'a> {
    pool: vk::DescriptorPool,
    device: &'a Device,
    descriptor_set: vk::DescriptorSet,
    ycbcr_descriptor_set: vk::DescriptorSet,
    committed: bool,
}

impl<'a> DescriptorSetGuard<'a> {
    fn new(device: &'a Device, pool: vk::DescriptorPool) -> Self {
        Self {
            pool,
            device,
            descriptor_set: vk::DescriptorSet::null(),
            ycbcr_descriptor_set: vk::DescriptorSet::null(),
            committed: false,
        }
    }

    fn set_descriptor_set(&mut self, set: vk::DescriptorSet) {
        self.descriptor_set = set;
    }

    fn set_ycbcr_descriptor_set(&mut self, set: vk::DescriptorSet) {
        self.ycbcr_descriptor_set = set;
    }

    fn descriptor_set(&self) -> vk::DescriptorSet {
        self.descriptor_set
    }

    fn ycbcr_descriptor_set(&self) -> vk::DescriptorSet {
        self.ycbcr_descriptor_set
    }

    /// Consume the guard and return the committed descriptor sets.
    /// After this call the guard will **not** free the sets on drop.
    fn commit(mut self) -> CommittedDescriptorSets {
        self.committed = true;
        CommittedDescriptorSets {
            descriptor_set: self.descriptor_set,
            ycbcr_descriptor_set: self.ycbcr_descriptor_set,
        }
    }
}

impl<'a> Drop for DescriptorSetGuard<'a> {
    fn drop(&mut self) {
        if !self.committed {
            let mut sets_to_free = Vec::new();
            if self.descriptor_set != vk::DescriptorSet::null() {
                sets_to_free.push(self.descriptor_set);
            }
            if self.ycbcr_descriptor_set != vk::DescriptorSet::null() {
                sets_to_free.push(self.ycbcr_descriptor_set);
            }
            if !sets_to_free.is_empty() {
                unsafe {
                    if let Err(e) = self.device.free_descriptor_sets(self.pool, &sets_to_free) {
                        let msg = format!(
                            "Vulkan: free_descriptor_sets failed in DescriptorSetGuard drop: {:?}",
                            e
                        );
                        if let Ok(c_msg) = std::ffi::CString::new(msg) {
                            ndk_sys::__android_log_print(
                                ndk_sys::android_LogPriority::ANDROID_LOG_ERROR.0 as _, // ERROR
                                std::ffi::CString::new("RustFilmic").unwrap().as_ptr(),
                                c_msg.as_ptr(),
                            );
                        }
                    }
                }
            }
        }
    }
}

/// RAII guard that owns AHB-imported Vulkan resources (image, memory, view)
/// during the fallible section of [`PreviewPipeline::render`].
///
/// If the guard is dropped without calling [`Self::commit`], the resources are
/// destroyed in the correct reverse order: view → image → memory.
struct AhbResourceGuard<'a> {
    device: &'a Device,
    ahb_image: vk::Image,
    ahb_memory: vk::DeviceMemory,
    ahb_view: vk::ImageView,
    committed: bool,
}

impl<'a> AhbResourceGuard<'a> {
    fn new(device: &'a Device, ahb_image: vk::Image, ahb_memory: vk::DeviceMemory) -> Self {
        Self {
            device,
            ahb_image,
            ahb_memory,
            ahb_view: vk::ImageView::null(),
            committed: false,
        }
    }

    fn set_ahb_view(&mut self, view: vk::ImageView) {
        self.ahb_view = view;
    }

    fn commit(mut self) -> (vk::Image, vk::DeviceMemory, vk::ImageView) {
        self.committed = true;
        (self.ahb_image, self.ahb_memory, self.ahb_view)
    }
}

impl<'a> Drop for AhbResourceGuard<'a> {
    fn drop(&mut self) {
        if !self.committed {
            unsafe {
                if self.ahb_view != vk::ImageView::null() {
                    self.device.destroy_image_view(self.ahb_view, None);
                }
                self.device.destroy_image(self.ahb_image, None);
                self.device.free_memory(self.ahb_memory, None);
            }
        }
    }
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
    ycbcr_rgba_image: crate::vulkan::gpu_pipeline::GpuImage2D,
    ycbcr_pipeline: vk::Pipeline,
    ycbcr_pipeline_layout: vk::PipelineLayout,
    ycbcr_descriptor_set_layout: vk::DescriptorSetLayout,
    frame_data: [Option<FrameData>; MAX_FRAMES_IN_FLIGHT],
    current_external_format: u64,
    ycbcr_conversion: vk::SamplerYcbcrConversion,
    ycbcr_sampler: vk::Sampler,
    pipeline_cache:
        std::sync::Mutex<std::collections::HashMap<(i32, bool, i32, i32), vk::Pipeline>>,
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
    /// Returns the Vulkan image handle for the intermediate (film-graded) output.
    pub fn intermediate_image(&self) -> vk::Image {
        self.intermediate_image.image
    }

    /// Returns the width of the intermediate image.
    pub fn intermediate_width(&self) -> u32 {
        self.swapchain_extent.width
    }

    /// Returns the height of the intermediate image.
    pub fn intermediate_height(&self) -> u32 {
        self.swapchain_extent.height
    }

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
        _matrix: Vec<f32>,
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

        let ycbcr_rgba_image = crate::vulkan::gpu_pipeline::GpuImage2D::new(
            instance,
            pdevice,
            device,
            extent.width,
            extent.height,
            vk::Format::R8G8B8A8_UNORM,
            vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::SAMPLED,
        )?;

        let descriptor_set_layout_bindings = [
            vk::DescriptorSetLayoutBinding::builder()
                .binding(crate::vulkan::shader_bindings::film_grade_image_preview::INPUT_TEX)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
                .build(),
            vk::DescriptorSetLayoutBinding::builder()
                .binding(crate::vulkan::shader_bindings::film_grade_image_preview::OUTPUT_TEX)
                .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
                .build(),
            vk::DescriptorSetLayoutBinding::builder()
                .binding(crate::vulkan::shader_bindings::film_grade_image_preview::LUT_TEX)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
                .build(),
            vk::DescriptorSetLayoutBinding::builder()
                .binding(crate::vulkan::shader_bindings::film_grade_image_preview::LUT_SAMP)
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

        let shader_source = crate::vulkan::shader_bindings::film_grade_image_preview::SOURCE;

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
            ycbcr_rgba_image,
            ycbcr_pipeline: vk::Pipeline::null(),
            ycbcr_pipeline_layout: vk::PipelineLayout::null(),
            ycbcr_descriptor_set_layout: vk::DescriptorSetLayout::null(),
            current_external_format: 0,
            ycbcr_conversion: vk::SamplerYcbcrConversion::null(),
            ycbcr_sampler: vk::Sampler::null(),
            pipeline_cache: std::sync::Mutex::new(std::collections::HashMap::new()),
            frame_data: std::array::from_fn(|_i| None),
        })
    }

    fn recreate_pipeline(
        &mut self,
        external_format: u64,
        ycbcr_model: vk::SamplerYcbcrModelConversion,
        ycbcr_range: vk::SamplerYcbcrRange,
        components: vk::ComponentMapping,
        x_chroma_offset: vk::ChromaLocation,
        y_chroma_offset: vk::ChromaLocation,
    ) -> Result<(), String> {
        unsafe {
            self.common
                .device
                .device_wait_idle()
                .map_err(|e| format!("Failed to wait for device idle: {:?}", e))?;

            // Destroy old resources
            // If the mutex is poisoned during recreate, recover to avoid leaking GPU resources.
            for (_, pipe) in self
                .pipeline_cache
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .drain()
            {
                self.common.device.destroy_pipeline(pipe, None);
            }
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
            if self.ycbcr_pipeline != vk::Pipeline::null() {
                self.common
                    .device
                    .destroy_pipeline(self.ycbcr_pipeline, None);
            }
            if self.ycbcr_pipeline_layout != vk::PipelineLayout::null() {
                self.common
                    .device
                    .destroy_pipeline_layout(self.ycbcr_pipeline_layout, None);
            }
            if self.ycbcr_descriptor_set_layout != vk::DescriptorSetLayout::null() {
                self.common
                    .device
                    .destroy_descriptor_set_layout(self.ycbcr_descriptor_set_layout, None);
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
                let mut sets_to_free = vec![old_data.descriptor_set];
                if old_data.ycbcr_descriptor_set != vk::DescriptorSet::null() {
                    sets_to_free.push(old_data.ycbcr_descriptor_set);
                }
                if let Err(e) = self
                    .common
                    .device
                    .free_descriptor_sets(self.common.descriptor_pool, &sets_to_free)
                {
                    eprintln!(
                        "Vulkan: free_descriptor_sets failed in recreate_pipeline: {:?}",
                        e
                    );
                }
                self.common
                    .device
                    .destroy_image_view(old_data.ahb_view, None);
                self.common.device.destroy_image(old_data.ahb_image, None);
                self.common.device.free_memory(old_data.ahb_memory, None);
                old_data.film_sim_buffer.destroy(&self.common.device);
            }

            // Create new resources if needed
            if external_format != 0 {
                let log_msg = format!(
                    "YCbCr conversion params: model={:?}, range={:?}, ext_fmt={}, x_chroma={:?}, y_chroma={:?}, components: r={:?} g={:?} b={:?} a={:?}",
                    ycbcr_model,
                    ycbcr_range,
                    external_format,
                    x_chroma_offset,
                    y_chroma_offset,
                    components.r,
                    components.g,
                    components.b,
                    components.a
                );
                let c_msg = std::ffi::CString::new(log_msg).unwrap();
                ndk_sys::__android_log_print(
                    ndk_sys::android_LogPriority::ANDROID_LOG_ERROR.0 as _,
                    std::ffi::CString::new("RustFilmic").unwrap().as_ptr(),
                    c_msg.as_ptr(),
                );

                // The camera ISP outputs BT.601 YCbCr with full range.
                // Force the correct model since the driver's suggested value
                // may be RGB_IDENTITY (no conversion), which causes green tint.
                let actual_model = if ycbcr_model == vk::SamplerYcbcrModelConversion::RGB_IDENTITY {
                    vk::SamplerYcbcrModelConversion::YCBCR_601
                } else {
                    ycbcr_model
                };

                let mut conversion_info = vk::SamplerYcbcrConversionCreateInfo::builder()
                    .format(vk::Format::UNDEFINED)
                    .ycbcr_model(actual_model)
                    .ycbcr_range(ycbcr_range)
                    .components(components)
                    .chroma_filter(vk::Filter::LINEAR)
                    .x_chroma_offset(x_chroma_offset)
                    .y_chroma_offset(y_chroma_offset)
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
                // Create YCbCr conversion compute pipeline
                let ycbcr_immutable_samplers = [self.ycbcr_sampler];
                let ycbcr_bindings = [
                    {
                        let mut b = vk::DescriptorSetLayoutBinding::builder()
                            .binding(0)
                            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                            .descriptor_count(1)
                            .stage_flags(vk::ShaderStageFlags::COMPUTE)
                            .build();
                        b.p_immutable_samplers = ycbcr_immutable_samplers.as_ptr();
                        b
                    },
                    vk::DescriptorSetLayoutBinding::builder()
                        .binding(1)
                        .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                        .descriptor_count(1)
                        .stage_flags(vk::ShaderStageFlags::COMPUTE)
                        .build(),
                ];
                let ycbcr_layout_info =
                    vk::DescriptorSetLayoutCreateInfo::builder().bindings(&ycbcr_bindings);
                self.ycbcr_descriptor_set_layout = self
                    .common
                    .device
                    .create_descriptor_set_layout(&ycbcr_layout_info, None)
                    .map_err(|e| {
                        format!("Failed to create YCbCr descriptor set layout: {:?}", e)
                    })?;

                let ycbcr_push_constant_ranges = [vk::PushConstantRange::builder()
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
                    .offset(0)
                    .size(8) // width: u32 + height: u32
                    .build()];
                let ycbcr_layouts = [self.ycbcr_descriptor_set_layout];
                let ycbcr_pipeline_layout_info = vk::PipelineLayoutCreateInfo::builder()
                    .set_layouts(&ycbcr_layouts)
                    .push_constant_ranges(&ycbcr_push_constant_ranges);
                self.ycbcr_pipeline_layout = self
                    .common
                    .device
                    .create_pipeline_layout(&ycbcr_pipeline_layout_info, None)
                    .map_err(|e| format!("Failed to create YCbCr pipeline layout: {:?}", e))?;

                // Load pre-compiled SPIR-V for YCbCr conversion shader
                let ycbcr_spv = include_bytes!(concat!(env!("OUT_DIR"), "/ycbcr_convert.spv"));
                let ycbcr_spv_words: Vec<u32> = ycbcr_spv
                    .chunks_exact(4)
                    .map(|chunk| u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
                    .collect();
                let ycbcr_shader_info =
                    vk::ShaderModuleCreateInfo::builder().code(&ycbcr_spv_words);
                let ycbcr_shader_module = self
                    .common
                    .device
                    .create_shader_module(&ycbcr_shader_info, None)
                    .map_err(|e| format!("Failed to create YCbCr shader module: {:?}", e))?;

                let ycbcr_main_name = std::ffi::CString::new("main").unwrap();
                let ycbcr_stage_info = vk::PipelineShaderStageCreateInfo::builder()
                    .stage(vk::ShaderStageFlags::COMPUTE)
                    .module(ycbcr_shader_module)
                    .name(&ycbcr_main_name);
                let ycbcr_pipeline_info = vk::ComputePipelineCreateInfo::builder()
                    .stage(ycbcr_stage_info.build())
                    .layout(self.ycbcr_pipeline_layout);
                self.ycbcr_pipeline = self
                    .common
                    .device
                    .create_compute_pipelines(
                        vk::PipelineCache::null(),
                        &[ycbcr_pipeline_info.build()],
                        None,
                    )
                    .map_err(|e| format!("Failed to create YCbCr pipeline: {:?}", e))?[0];

                self.common
                    .device
                    .destroy_shader_module(ycbcr_shader_module, None);
            }

            // Recreate DescriptorSetLayout
            let immutable_samplers = [self.ycbcr_sampler];
            let mut bindings = vec![
                vk::DescriptorSetLayoutBinding::builder()
                    .binding(crate::vulkan::shader_bindings::film_grade_image_preview::INPUT_TEX)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
                    .build(),
                vk::DescriptorSetLayoutBinding::builder()
                    .binding(crate::vulkan::shader_bindings::film_grade_image_preview::OUTPUT_TEX)
                    .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
                    .build(),
                vk::DescriptorSetLayoutBinding::builder()
                    .binding(crate::vulkan::shader_bindings::film_grade_image_preview::LUT_TEX)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
                    .build(),
                vk::DescriptorSetLayoutBinding::builder()
                    .binding(crate::vulkan::shader_bindings::film_grade_image_preview::LUT_SAMP)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
                    .build(),
            ];

            bindings.push(
                vk::DescriptorSetLayoutBinding::builder()
                    .binding(crate::vulkan::shader_bindings::film_grade_image_preview::FILM_SIM)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
                    .build(),
            );

            // INPUT_SAMP is still needed for get_blurred_pixel_color's textureSampleLevel
            if external_format != 0 {
                let mut b4 = vk::DescriptorSetLayoutBinding::builder()
                    .binding(crate::vulkan::shader_bindings::film_grade_image_preview::INPUT_SAMP)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
                    .build();
                b4.p_immutable_samplers = immutable_samplers.as_ptr();
                bindings.push(b4);
            } else {
                bindings.push(
                    vk::DescriptorSetLayoutBinding::builder()
                        .binding(
                            crate::vulkan::shader_bindings::film_grade_image_preview::INPUT_SAMP,
                        )
                        .descriptor_type(vk::DescriptorType::SAMPLER)
                        .descriptor_count(1)
                        .stage_flags(vk::ShaderStageFlags::COMPUTE)
                        .build(),
                );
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
                crate::vulkan::shader_bindings::film_grade_image_preview::SOURCE,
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
        thermal_throttled: bool,
    ) -> Result<(), String> {
        unsafe {
            ndk_sys::__android_log_print(
                ndk_sys::android_LogPriority::ANDROID_LOG_ERROR.0 as _,
                std::ffi::CString::new("RustFilmic").unwrap().as_ptr(),
                std::ffi::CString::new("Entering render").unwrap().as_ptr(),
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
                .wait_for_fences(&[self.in_flight_fences[self.current_frame]], true, u64::MAX)
                .map_err(|e| format!("Failed to wait for fences: {:?}", e))?;
            ndk_sys::__android_log_print(
                ndk_sys::android_LogPriority::ANDROID_LOG_ERROR.0 as _,
                std::ffi::CString::new("RustFilmic").unwrap().as_ptr(),
                std::ffi::CString::new("Fences waited successfully")
                    .unwrap()
                    .as_ptr(),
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
                    let c_msg = std::ffi::CString::new(msg).unwrap();
                    ndk_sys::__android_log_print(
                        ndk_sys::android_LogPriority::ANDROID_LOG_WARN.0 as _, // WARNING
                        std::ffi::CString::new("RustFilmic").unwrap().as_ptr(),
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
                let c_msg =
                    std::ffi::CString::new("Vulkan: acquire_next_image returned suboptimal")
                        .unwrap();
                ndk_sys::__android_log_print(
                    ndk_sys::android_LogPriority::ANDROID_LOG_WARN.0 as _, // WARNING
                    std::ffi::CString::new("RustFilmic").unwrap().as_ptr(),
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

            {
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
            }

            // Create FilmSimUniforms buffer for this frame (the old one was freed with frame_data above)
            let film_sim_buffer = crate::vulkan::memory::GpuBuffer::new(
                &self.instance,
                self.pdevice,
                &self.common.device,
                80, // Size of FilmSimUniforms
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )
            .map_err(|e| format!("Failed to create film_sim_buffer: {:?}", e))?;

            // Update FilmSimUniforms buffer
            let recipe = crate::recipe::get_active_recipe();
            let uniforms = crate::vulkan::pipeline::FilmSimUniforms {
                matrix: recipe.color_matrix,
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
                let ycbcr_pc = [desc.width, desc.height];
                let ycbcr_pc_slice = std::slice::from_raw_parts(
                    ycbcr_pc.as_ptr().cast::<u8>(),
                    std::mem::size_of_val(&ycbcr_pc),
                );
                self.common.device.cmd_push_constants(
                    cmdbuf,
                    self.ycbcr_pipeline_layout,
                    vk::ShaderStageFlags::COMPUTE,
                    0,
                    ycbcr_pc_slice,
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
                    let c_msg = std::ffi::CString::new(msg).unwrap();
                    ndk_sys::__android_log_print(
                        ndk_sys::android_LogPriority::ANDROID_LOG_WARN.0 as _, // WARNING
                        std::ffi::CString::new("RustFilmic").unwrap().as_ptr(),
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
                std::ffi::CString::new("RustFilmic").unwrap().as_ptr(),
                std::ffi::CString::new("Frame rendered and presented")
                    .unwrap()
                    .as_ptr(),
            );
            Ok(())
        }
    }

    unsafe fn get_or_create_specialized_pipeline(
        &self,
        log_mode: i32,
        lut_enabled: bool,
        tonemap_mode: i32,
        is_raw: i32,
    ) -> Result<vk::Pipeline, String> {
        let key = (log_mode, lut_enabled, tonemap_mode, is_raw);
        {
            let cache = self
                .pipeline_cache
                .lock()
                .map_err(|e| format!("Failed to lock pipeline cache: {:?}", e))?;
            if let Some(&pipeline) = cache.get(&key) {
                return Ok(pipeline);
            }
        }

        let spec_source = crate::vulkan::pipeline::get_specialized_shader_source(
            crate::vulkan::shader_bindings::film_grade_image_preview_specialized::SOURCE,
            log_mode,
            lut_enabled,
            tonemap_mode,
            is_raw,
        );

        let shader_module =
            crate::vulkan::pipeline::create_compute_shader(&self.common.device, &spec_source)
                .map_err(|e| format!("Failed to compile specialized preview shader: {:?}", e))?;

        let main_name = std::ffi::CString::new("main").unwrap();
        let shader_stage_info = vk::PipelineShaderStageCreateInfo::builder()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(shader_module.module())
            .name(&main_name);

        let pipeline_info = vk::ComputePipelineCreateInfo::builder()
            .stage(shader_stage_info.build())
            .layout(self.pipeline_layout);

        let pipeline = unsafe {
            self.common
                .device
                .create_compute_pipelines(vk::PipelineCache::null(), &[pipeline_info.build()], None)
                .map_err(|e| {
                    format!(
                        "Failed to create specialized preview compute pipeline: {:?}",
                        e
                    )
                })?[0]
        };

        self.pipeline_cache
            .lock()
            .map_err(|e| format!("Failed to lock pipeline cache for insert: {:?}", e))?
            .insert(key, pipeline);

        Ok(pipeline)
    }
}

impl Drop for PreviewPipeline {
    fn drop(&mut self) {
        unsafe {
            if let Err(e) = self.common.device.device_wait_idle() {
                let msg = format!("Vulkan: device_wait_idle failed in drop: {:?}", e);
                let c_msg = std::ffi::CString::new(msg).unwrap();
                ndk_sys::__android_log_print(
                    ndk_sys::android_LogPriority::ANDROID_LOG_ERROR.0 as _, // ERROR
                    std::ffi::CString::new("RustFilmic").unwrap().as_ptr(),
                    c_msg.as_ptr(),
                );
            }

            for old_data in self.frame_data.iter_mut().filter_map(|d| d.take()) {
                let mut sets_to_free = vec![old_data.descriptor_set];
                if old_data.ycbcr_descriptor_set != vk::DescriptorSet::null() {
                    sets_to_free.push(old_data.ycbcr_descriptor_set);
                }
                if let Err(e) = self
                    .common
                    .device
                    .free_descriptor_sets(self.common.descriptor_pool, &sets_to_free)
                {
                    let msg = format!("Vulkan: free_descriptor_sets failed in drop: {:?}", e);
                    let c_msg = std::ffi::CString::new(msg).unwrap();
                    ndk_sys::__android_log_print(
                        ndk_sys::android_LogPriority::ANDROID_LOG_ERROR.0 as _, // ERROR
                        std::ffi::CString::new("RustFilmic").unwrap().as_ptr(),
                        c_msg.as_ptr(),
                    );
                }
                self.common
                    .device
                    .destroy_image_view(old_data.ahb_view, None);
                self.common.device.destroy_image(old_data.ahb_image, None);
                self.common.device.free_memory(old_data.ahb_memory, None);
                old_data.film_sim_buffer.destroy(&self.common.device);
            }

            if self.ycbcr_sampler != vk::Sampler::null() {
                self.common.device.destroy_sampler(self.ycbcr_sampler, None);
            }
            if self.ycbcr_conversion != vk::SamplerYcbcrConversion::null() {
                self.common
                    .device
                    .destroy_sampler_ycbcr_conversion(self.ycbcr_conversion, None);
            }

            self.intermediate_image.destroy(&self.common.device);
            self.ycbcr_rgba_image.destroy(&self.common.device);
            if self.ycbcr_pipeline != vk::Pipeline::null() {
                self.common
                    .device
                    .destroy_pipeline(self.ycbcr_pipeline, None);
            }
            if self.ycbcr_pipeline_layout != vk::PipelineLayout::null() {
                self.common
                    .device
                    .destroy_pipeline_layout(self.ycbcr_pipeline_layout, None);
            }
            if self.ycbcr_descriptor_set_layout != vk::DescriptorSetLayout::null() {
                self.common
                    .device
                    .destroy_descriptor_set_layout(self.ycbcr_descriptor_set_layout, None);
            }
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
            // If the mutex is poisoned during drop(), recover to avoid leaking GPU resources.
            for (_, pipe) in self
                .pipeline_cache
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .drain()
            {
                self.common.device.destroy_pipeline(pipe, None);
            }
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
