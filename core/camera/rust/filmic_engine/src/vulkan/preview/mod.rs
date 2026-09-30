mod guards;
mod render;

use ash::{Device, vk};
use guards::FrameData;

const MAX_FRAMES_IN_FLIGHT: usize = 2;

use crate::vulkan::pipeline::GPU_FENCE_TIMEOUT_NS;

/// Push constants for the YCbCr-to-RGBA conversion compute shader.
#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct YcbcrPushConstants {
    pub width: u32,
    pub height: u32,
}

pub struct SwapchainBundle {
    pub swapchain: vk::SwapchainKHR,
    pub loader: ash::khr::swapchain::Device,
    pub surface_format: vk::SurfaceFormatKHR,
    pub extent: vk::Extent2D,
    pub ahb_fn: ash::android::external_memory_android_hardware_buffer::DeviceFn,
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

    swapchain_loader: ash::khr::swapchain::Device,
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
    ahb_fn: ash::android::external_memory_android_hardware_buffer::DeviceFn,

    intermediate_image: crate::vulkan::gpu_image::GpuImage2D,
    ycbcr_rgba_image: crate::vulkan::gpu_image::GpuImage2D,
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
        device: &Device,
        pdevice: vk::PhysicalDevice,
        surface: vk::SurfaceKHR,
    ) -> Result<SwapchainBundle, String> {
        let surface_loader = ash::khr::surface::Instance::new(entry, instance);
        let swapchain_support =
            crate::vulkan::swapchain::query_swapchain_support(&surface_loader, surface, pdevice)?;

        let first_format = swapchain_support
            .formats
            .first()
            .copied()
            .ok_or_else(|| "Swapchain supports zero surface formats".to_string())?;
        let surface_format = swapchain_support
            .formats
            .iter()
            .find(|f| f.format == vk::Format::R8G8B8A8_UNORM)
            .copied()
            .unwrap_or(first_format);
        let extent = swapchain_support.capabilities.current_extent;

        let swapchain_loader = ash::khr::swapchain::Device::new(instance, device);

        let swapchain_create_info = vk::SwapchainCreateInfoKHR::default()
            .surface(surface)
            .min_image_count({
                let desired = swapchain_support.capabilities.min_image_count + 1;
                let max = swapchain_support.capabilities.max_image_count;
                if max > 0 { desired.min(max) } else { desired }
            })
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

        let ahb_fn =
            ash::android::external_memory_android_hardware_buffer::DeviceFn::load(|name| {
                // SAFETY: Instance handle is valid; transmuting the returned fn pointer to its concrete type.
                unsafe {
                    std::mem::transmute(
                        entry.get_instance_proc_addr(instance.handle(), name.as_ptr()),
                    )
                }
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
        swapchain_loader: &ash::khr::swapchain::Device,
        swapchain: vk::SwapchainKHR,
        surface_format: vk::SurfaceFormatKHR,
    ) -> Result<(Vec<vk::Image>, Vec<vk::ImageView>), String> {
        let swapchain_images = {
            // SAFETY: Swapchain was just created successfully.
            unsafe {
                swapchain_loader
                    .get_swapchain_images(swapchain)
                    .map_err(|e| format!("Failed to get swapchain images: {:?}", e))?
            }
        };

        let swapchain_image_views: Result<Vec<vk::ImageView>, String> = swapchain_images
            .iter()
            .map(|&image| {
                let view_info = vk::ImageViewCreateInfo::default()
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

    /// Creates a new preview renderer backed by a Vulkan swapchain.
    ///
    /// Initialises the swapchain, compute pipeline, command buffers, and
    /// synchronisation primitives needed for real-time preview rendering.
    ///
    /// # Errors
    ///
    /// Returns an error if swapchain, pipeline, or resource creation fails.
    pub fn new(
        entry: &ash::Entry,
        instance: &ash::Instance,
        device: &Device,
        pdevice: vk::PhysicalDevice,
        surface: vk::SurfaceKHR,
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

        let intermediate_image = crate::vulkan::gpu_image::GpuImage2D::new(
            instance,
            pdevice,
            device,
            extent.width,
            extent.height,
            vk::Format::R8G8B8A8_UNORM,
            vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::TRANSFER_SRC,
        )?;

        let ycbcr_rgba_image = crate::vulkan::gpu_image::GpuImage2D::new(
            instance,
            pdevice,
            device,
            extent.width,
            extent.height,
            vk::Format::R8G8B8A8_UNORM,
            vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::SAMPLED,
        )?;

        let descriptor_set_layout_bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(crate::vulkan::shader_bindings::film_grade_image_preview::INPUT_TEX)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(crate::vulkan::shader_bindings::film_grade_image_preview::OUTPUT_TEX)
                .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(crate::vulkan::shader_bindings::film_grade_image_preview::LUT_TEX)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(crate::vulkan::shader_bindings::film_grade_image_preview::LUT_SAMP)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(crate::vulkan::shader_bindings::film_grade_image_preview::BLURRED_TEX)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(crate::vulkan::shader_bindings::film_grade_image_preview::FILM_SIM)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(crate::vulkan::shader_bindings::film_grade_image_preview::INPUT_SAMP)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
        ];

        let descriptor_set_layout_info =
            vk::DescriptorSetLayoutCreateInfo::default().bindings(&descriptor_set_layout_bindings);
        // SAFETY: Valid device and layout create info.
        let descriptor_set_layout = unsafe {
            device
                .create_descriptor_set_layout(&descriptor_set_layout_info, None)
                .map_err(|e| format!("Failed to create descriptor set layout: {:?}", e))?
        };

        let shader_source = crate::vulkan::shader_bindings::film_grade_image_preview::SOURCE;

        let shader_module = crate::vulkan::pipeline::create_compute_shader(device, shader_source)
            .map_err(|e| format!("Failed to create compute shader: {:?}", e))?;

        let push_constant_ranges = [vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::COMPUTE)
            .offset(0)
            .size(size_of::<PushConstants>() as u32)];

        let layouts = [descriptor_set_layout];
        let pipeline_layout_info = vk::PipelineLayoutCreateInfo::default()
            .set_layouts(&layouts)
            .push_constant_ranges(&push_constant_ranges);
        // SAFETY: Valid device, descriptor set layout, and push constant ranges.
        let pipeline_layout = unsafe {
            device
                .create_pipeline_layout(&pipeline_layout_info, None)
                .map_err(|e| format!("Failed to create pipeline layout: {:?}", e))?
        };

        let main_name = c"main";
        let shader_stage_info = vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(shader_module.module())
            .name(main_name);

        let pipeline_info = vk::ComputePipelineCreateInfo::default()
            .stage(shader_stage_info)
            .layout(pipeline_layout);

        // SAFETY: Valid device, pipeline layout, and shader module.
        let pipeline = unsafe {
            device
                .create_compute_pipelines(vk::PipelineCache::null(), &[pipeline_info], None)
                .map_err(|e| format!("Failed to create compute pipelines: {:?}", e))?[0]
        };

        let queue_family_index = 0;
        // SAFETY: Queue family and index are within valid ranges.
        let queue = unsafe { device.get_device_queue(queue_family_index, 0) };

        let pool_info = vk::CommandPoolCreateInfo::default()
            .queue_family_index(queue_family_index)
            .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
        // SAFETY: Valid device and queue family index.
        let command_pool = unsafe {
            device
                .create_command_pool(&pool_info, None)
                .map_err(|e| format!("Failed to create command pool: {:?}", e))?
        };

        let alloc_info = vk::CommandBufferAllocateInfo::default()
            .command_pool(command_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(MAX_FRAMES_IN_FLIGHT as u32);
        // SAFETY: Valid device and command pool.
        let command_buffers = unsafe {
            device
                .allocate_command_buffers(&alloc_info)
                .map_err(|e| format!("Failed to allocate command buffers: {:?}", e))?
        };

        let mut image_available_semaphores = vec![];
        let mut render_finished_semaphores = vec![];
        let mut in_flight_fences = vec![];

        let semaphore_info = vk::SemaphoreCreateInfo::default();
        let fence_info = vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED);

        for _ in 0..MAX_FRAMES_IN_FLIGHT {
            // SAFETY: Valid device and semaphore create info.
            image_available_semaphores.push(unsafe {
                device
                    .create_semaphore(&semaphore_info, None)
                    .map_err(|e| format!("Failed to create semaphore: {:?}", e))?
            });
            // SAFETY: Valid device and semaphore create info.
            render_finished_semaphores.push(unsafe {
                device
                    .create_semaphore(&semaphore_info, None)
                    .map_err(|e| format!("Failed to create semaphore: {:?}", e))?
            });
            // SAFETY: Valid device and fence create info.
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
        // SAFETY: Device is waited idle above. All destroyed handles were created by this device.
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
                    log::error!(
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
                if let Ok(c_msg) = std::ffi::CString::new(log_msg) {
                    ndk_sys::__android_log_print(
                        ndk_sys::android_LogPriority::ANDROID_LOG_ERROR.0 as _,
                        c"RustFilmic".as_ptr(),
                        c_msg.as_ptr(),
                    );
                }

                // The camera ISP outputs BT.601 YCbCr with full range.
                // Force the correct model since the driver's suggested value
                // may be RGB_IDENTITY (no conversion), which causes green tint.
                let actual_model = if ycbcr_model == vk::SamplerYcbcrModelConversion::RGB_IDENTITY {
                    vk::SamplerYcbcrModelConversion::YCBCR_601
                } else {
                    ycbcr_model
                };

                let mut conversion_info = vk::SamplerYcbcrConversionCreateInfo::default()
                    .format(vk::Format::UNDEFINED)
                    .ycbcr_model(actual_model)
                    .ycbcr_range(ycbcr_range)
                    .components(components)
                    .chroma_filter(vk::Filter::LINEAR)
                    .x_chroma_offset(x_chroma_offset)
                    .y_chroma_offset(y_chroma_offset)
                    .force_explicit_reconstruction(false);

                let mut external_format_info =
                    vk::ExternalFormatANDROID::default().external_format(external_format);
                conversion_info = conversion_info.push_next(&mut external_format_info);

                self.ycbcr_conversion = self
                    .common
                    .device
                    .create_sampler_ycbcr_conversion(&conversion_info, None)
                    .map_err(|e| format!("Failed to create YCbCr conversion: {:?}", e))?;

                let mut sampler_info = vk::SamplerCreateInfo::default()
                    .mag_filter(vk::Filter::LINEAR)
                    .min_filter(vk::Filter::LINEAR)
                    .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                    .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE);

                let mut conversion_holder =
                    vk::SamplerYcbcrConversionInfo::default().conversion(self.ycbcr_conversion);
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
                        let mut b = vk::DescriptorSetLayoutBinding::default()
                            .binding(0)
                            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                            .descriptor_count(1)
                            .stage_flags(vk::ShaderStageFlags::COMPUTE);
                        b.p_immutable_samplers = ycbcr_immutable_samplers.as_ptr();
                        b
                    },
                    vk::DescriptorSetLayoutBinding::default()
                        .binding(1)
                        .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                        .descriptor_count(1)
                        .stage_flags(vk::ShaderStageFlags::COMPUTE),
                ];
                let ycbcr_layout_info =
                    vk::DescriptorSetLayoutCreateInfo::default().bindings(&ycbcr_bindings);
                self.ycbcr_descriptor_set_layout = self
                    .common
                    .device
                    .create_descriptor_set_layout(&ycbcr_layout_info, None)
                    .map_err(|e| {
                        format!("Failed to create YCbCr descriptor set layout: {:?}", e)
                    })?;

                let ycbcr_push_constant_ranges = [vk::PushConstantRange::default()
                    .stage_flags(vk::ShaderStageFlags::COMPUTE)
                    .offset(0)
                    .size(size_of::<YcbcrPushConstants>() as u32)];
                let ycbcr_layouts = [self.ycbcr_descriptor_set_layout];
                let ycbcr_pipeline_layout_info = vk::PipelineLayoutCreateInfo::default()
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
                    vk::ShaderModuleCreateInfo::default().code(&ycbcr_spv_words);
                let ycbcr_shader_module = self
                    .common
                    .device
                    .create_shader_module(&ycbcr_shader_info, None)
                    .map_err(|e| format!("Failed to create YCbCr shader module: {:?}", e))?;

                let ycbcr_main_name = c"main";
                let ycbcr_stage_info = vk::PipelineShaderStageCreateInfo::default()
                    .stage(vk::ShaderStageFlags::COMPUTE)
                    .module(ycbcr_shader_module)
                    .name(&ycbcr_main_name);
                let ycbcr_pipeline_info = vk::ComputePipelineCreateInfo::default()
                    .stage(ycbcr_stage_info)
                    .layout(self.ycbcr_pipeline_layout);
                self.ycbcr_pipeline = self
                    .common
                    .device
                    .create_compute_pipelines(
                        vk::PipelineCache::null(),
                        &[ycbcr_pipeline_info],
                        None,
                    )
                    .map_err(|e| format!("Failed to create YCbCr pipeline: {:?}", e))?[0];

                self.common
                    .device
                    .destroy_shader_module(ycbcr_shader_module, None);
            }

            // Recreate DescriptorSetLayout
            let bindings = [
                vk::DescriptorSetLayoutBinding::default()
                    .binding(crate::vulkan::shader_bindings::film_grade_image_preview::INPUT_TEX)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE),
                vk::DescriptorSetLayoutBinding::default()
                    .binding(crate::vulkan::shader_bindings::film_grade_image_preview::OUTPUT_TEX)
                    .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE),
                vk::DescriptorSetLayoutBinding::default()
                    .binding(crate::vulkan::shader_bindings::film_grade_image_preview::LUT_TEX)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE),
                vk::DescriptorSetLayoutBinding::default()
                    .binding(crate::vulkan::shader_bindings::film_grade_image_preview::LUT_SAMP)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE),
                vk::DescriptorSetLayoutBinding::default()
                    .binding(crate::vulkan::shader_bindings::film_grade_image_preview::BLURRED_TEX)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE),
                vk::DescriptorSetLayoutBinding::default()
                    .binding(crate::vulkan::shader_bindings::film_grade_image_preview::FILM_SIM)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE),
                vk::DescriptorSetLayoutBinding::default()
                    .binding(crate::vulkan::shader_bindings::film_grade_image_preview::INPUT_SAMP)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE),
            ];

            let layout_info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings);
            self.descriptor_set_layout = self
                .common
                .device
                .create_descriptor_set_layout(&layout_info, None)
                .map_err(|e| format!("Failed to create descriptor set layout: {:?}", e))?;

            // Recreate PipelineLayout
            let push_constant_ranges = [vk::PushConstantRange::default()
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
                .offset(0)
                .size(size_of::<PushConstants>() as u32)];

            let layouts = [self.descriptor_set_layout];
            let pipeline_layout_info = vk::PipelineLayoutCreateInfo::default()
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

            let main_name = c"main";
            let shader_stage_info = vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::COMPUTE)
                .module(shader_module.module())
                .name(&main_name);

            let pipeline_info = vk::ComputePipelineCreateInfo::default()
                .stage(shader_stage_info)
                .layout(self.pipeline_layout);

            self.pipeline = self
                .common
                .device
                .create_compute_pipelines(vk::PipelineCache::null(), &[pipeline_info], None)
                .map_err(|e| format!("Failed to create Compute Pipeline: {:?}", e))?[0];

            self.current_external_format = external_format;
        }
        Ok(())
    }

    unsafe fn get_or_create_specialized_pipeline(
        &self,
        log_mode: i32,
        lut_enabled: bool,
        tonemap_mode: i32,
        is_raw: i32,
    ) -> Result<vk::Pipeline, String> {
        let key = (log_mode, lut_enabled, tonemap_mode, is_raw);
        let mut cache = self
            .pipeline_cache
            .lock()
            .map_err(|e| format!("Failed to lock pipeline cache: {:?}", e))?;
        if let Some(&pipeline) = cache.get(&key) {
            return Ok(pipeline);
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

        let main_name = c"main";
        let shader_stage_info = vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(shader_module.module())
            .name(&main_name);

        let pipeline_info = vk::ComputePipelineCreateInfo::default()
            .stage(shader_stage_info)
            .layout(self.pipeline_layout);

        // SAFETY: Valid device, pipeline layout, and shader module.
        let pipeline = unsafe {
            self.common
                .device
                .create_compute_pipelines(vk::PipelineCache::null(), &[pipeline_info], None)
                .map_err(|e| {
                    format!(
                        "Failed to create specialized preview compute pipeline: {:?}",
                        e
                    )
                })?[0]
        };

        cache.insert(key, pipeline);

        Ok(pipeline)
    }
}

impl Drop for PreviewPipeline {
    fn drop(&mut self) {
        // SAFETY: Device is waited idle first. All handles were created by this device.
        unsafe {
            if let Err(e) = self.common.device.device_wait_idle() {
                let msg = format!("Vulkan: device_wait_idle failed in drop: {:?}", e);
                let c_msg = std::ffi::CString::new(msg).unwrap_or_default();
                ndk_sys::__android_log_print(
                    ndk_sys::android_LogPriority::ANDROID_LOG_ERROR.0 as _, // ERROR
                    c"RustFilmic".as_ptr(),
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
                    let c_msg = std::ffi::CString::new(msg).unwrap_or_default();
                    ndk_sys::__android_log_print(
                        ndk_sys::android_LogPriority::ANDROID_LOG_ERROR.0 as _, // ERROR
                        c"RustFilmic".as_ptr(),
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
