//! RAII initialization guard, swapchain creation, and compute pipeline setup for
//! [`super::PreviewPipeline`].

use ash::{Device, vk};

use super::{
    MAX_FRAMES_IN_FLIGHT, PREVIEW_INTERMEDIATE_FORMAT, PREVIEW_YCBCR_RGBA_FORMAT, PreviewPipeline,
    SwapchainBundle, ahb_cache::AhbImportCache,
};
use crate::vulkan::{gpu_image::GpuImage2D, pipeline::PushConstants};

pub(super) unsafe fn destroy_compute_pipeline_triple(
    device: &Device,
    dsl: vk::DescriptorSetLayout,
    layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
) {
    // SAFETY: Caller guarantees device is idle or handles were never submitted and belong to `device`.
    unsafe {
        if pipeline != vk::Pipeline::null() {
            device.destroy_pipeline(pipeline, None);
        }
        if layout != vk::PipelineLayout::null() {
            device.destroy_pipeline_layout(layout, None);
        }
        if dsl != vk::DescriptorSetLayout::null() {
            device.destroy_descriptor_set_layout(dsl, None);
        }
    }
}

pub(super) fn allocate_adv_color_storage_buffer(
    instance: &ash::Instance,
    pdevice: vk::PhysicalDevice,
    device: &Device,
    initial_words: &[[f32; 4]],
) -> Result<crate::vulkan::memory::GpuBuffer, String> {
    let min_bytes = size_of_val(&crate::gpu_compute_pipeline::INACTIVE_ADVANCED_COLOR_WORDS) as u64;
    let byte_len = (size_of_val(initial_words) as u64).max(min_bytes);
    let buf = crate::vulkan::memory::GpuBuffer::new_persistently_mapped(
        instance,
        pdevice,
        device,
        byte_len,
        vk::BufferUsageFlags::STORAGE_BUFFER,
    )
    .map_err(|e| format!("Failed to create persistently mapped adv_color_buffer: {e}"))?;
    let payload = if initial_words.is_empty() {
        crate::gpu_compute_pipeline::INACTIVE_ADVANCED_COLOR_WORDS.as_slice()
    } else {
        initial_words
    };
    if let Err(err) = buf.write_data(device, payload) {
        buf.destroy(device);
        return Err(format!("Failed initializing adv_color_buffer: {err}"));
    }
    Ok(buf)
}

/// RAII cleanup guard destroying any partially constructed [`PreviewPipeline`] Vulkan handles in
/// strict reverse dependency order if [`PreviewPipeline::new`] returns an error before completion.
struct PreviewPipelineInitGuard {
    common: Option<crate::vulkan::common::VulkanCommon>,
    swapchain: Option<(ash::khr::swapchain::Device, vk::SwapchainKHR)>,
    swapchain_image_views: Vec<vk::ImageView>,
    intermediate_images: Option<[GpuImage2D; MAX_FRAMES_IN_FLIGHT]>,
    ycbcr_rgba_images: Option<[GpuImage2D; MAX_FRAMES_IN_FLIGHT]>,
    pipeline_handles: (vk::DescriptorSetLayout, vk::PipelineLayout, vk::Pipeline),
    film_grade_descriptor_sets: [vk::DescriptorSet; MAX_FRAMES_IN_FLIGHT],
    command_pool: vk::CommandPool,
    queue_family_index: u32,
    image_available_semaphores: Vec<vk::Semaphore>,
    render_finished_semaphores: Vec<vk::Semaphore>,
    in_flight_fences: Vec<vk::Fence>,
    film_sim_buffers: [Option<crate::vulkan::memory::GpuBuffer>; MAX_FRAMES_IN_FLIGHT],
    adv_color_buffers: [Option<crate::vulkan::memory::GpuBuffer>; MAX_FRAMES_IN_FLIGHT],
}

impl PreviewPipelineInitGuard {
    fn new(common: crate::vulkan::common::VulkanCommon) -> Self {
        Self {
            common: Some(common),
            swapchain: None,
            swapchain_image_views: Vec::new(),
            intermediate_images: None,
            ycbcr_rgba_images: None,
            pipeline_handles: (
                vk::DescriptorSetLayout::null(),
                vk::PipelineLayout::null(),
                vk::Pipeline::null(),
            ),
            film_grade_descriptor_sets: [vk::DescriptorSet::null(); MAX_FRAMES_IN_FLIGHT],
            command_pool: vk::CommandPool::null(),
            queue_family_index: 0,
            image_available_semaphores: Vec::with_capacity(MAX_FRAMES_IN_FLIGHT),
            render_finished_semaphores: Vec::with_capacity(MAX_FRAMES_IN_FLIGHT),
            in_flight_fences: Vec::with_capacity(MAX_FRAMES_IN_FLIGHT),
            film_sim_buffers: std::array::from_fn(|_| None),
            adv_color_buffers: std::array::from_fn(|_| None),
        }
    }

    fn common_ref(&self) -> Result<&crate::vulkan::common::VulkanCommon, String> {
        self.common
            .as_ref()
            .ok_or_else(|| "PreviewPipeline init guard missing VulkanCommon".to_string())
    }

    fn init_frame_sync_objects(
        &mut self,
        instance: &ash::Instance,
        pdevice: vk::PhysicalDevice,
        queue_family_index: u32,
        swapchain_image_count: usize,
    ) -> Result<Vec<vk::CommandBuffer>, String> {
        self.queue_family_index = queue_family_index;
        let device = self.common_ref()?.device.clone();
        let pool_info = vk::CommandPoolCreateInfo::default()
            .queue_family_index(queue_family_index)
            .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
        // SAFETY: Valid device and queue family index; owned by `self` on any later error.
        self.command_pool = unsafe {
            device
                .create_command_pool(&pool_info, None)
                .map_err(|e| format!("Failed to create command pool: {e:?}"))?
        };
        let frame_count = u32::try_from(MAX_FRAMES_IN_FLIGHT)
            .map_err(|e| format!("MAX_FRAMES_IN_FLIGHT overflowed u32: {e}"))?;
        let alloc_info = vk::CommandBufferAllocateInfo::default()
            .command_pool(self.command_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(frame_count);
        // SAFETY: Valid device and command pool.
        let command_buffers = unsafe {
            device
                .allocate_command_buffers(&alloc_info)
                .map_err(|e| format!("Failed to allocate command buffers: {e:?}"))?
        };
        let sem_info = vk::SemaphoreCreateInfo::default();
        let fence_info = vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED);
        for slot in 0..MAX_FRAMES_IN_FLIGHT {
            // SAFETY: Valid device and sync primitive create infos.
            unsafe {
                self.image_available_semaphores.push(
                    device
                        .create_semaphore(&sem_info, None)
                        .map_err(|e| format!("Failed to create semaphore: {e:?}"))?,
                );
                self.in_flight_fences.push(
                    device
                        .create_fence(&fence_info, None)
                        .map_err(|e| format!("Failed to create fence: {e:?}"))?,
                );
            }
            let buf = self
                .common_ref()?
                .allocate_film_sim_uniform_buffer(instance, pdevice)?;
            self.film_sim_buffers[slot] = Some(buf);
            let adv_buf = allocate_adv_color_storage_buffer(
                instance,
                pdevice,
                &device,
                &crate::gpu_compute_pipeline::INACTIVE_ADVANCED_COLOR_WORDS,
            )?;
            self.adv_color_buffers[slot] = Some(adv_buf);
        }
        let render_sem_count = swapchain_image_count.max(MAX_FRAMES_IN_FLIGHT);
        self.render_finished_semaphores.reserve(render_sem_count);
        for _ in 0..render_sem_count {
            // SAFETY: Valid device and semaphore create info; one semaphore per swapchain image
            // guarantees `vkQueueSubmit` never re-signals a semaphore still held by presentation
            // (`VUID-vkQueueSubmit-pSignalSemaphores-00067`).
            unsafe {
                self.render_finished_semaphores.push(
                    device
                        .create_semaphore(&sem_info, None)
                        .map_err(|e| format!("Failed to create render semaphore: {e:?}"))?,
                );
            }
        }
        Ok(command_buffers)
    }

    fn into_pipeline(
        mut self,
        (instance, pdevice, queue): (ash::Instance, vk::PhysicalDevice, vk::Queue),
        (swapchain_images, swapchain_extent, ahb_fn): (
            Vec<vk::Image>,
            vk::Extent2D,
            ash::android::external_memory_android_hardware_buffer::DeviceFn,
        ),
        command_buffers: Vec<vk::CommandBuffer>,
    ) -> Result<PreviewPipeline, String> {
        let ready = self.common.is_some()
            && self.swapchain.is_some()
            && self.intermediate_images.is_some()
            && self.ycbcr_rgba_images.is_some();
        if !ready {
            return Err("PreviewPipeline init guard missing required handles".to_string());
        }
        let Some((swapchain_loader, swapchain)) = self.swapchain.take() else {
            return Err("Missing swapchain".to_string());
        };
        let Some(intermediate_images) = self.intermediate_images.take() else {
            return Err("Missing intermediate images".to_string());
        };
        let Some(ycbcr_rgba_images) = self.ycbcr_rgba_images.take() else {
            return Err("Missing ycbcr images".to_string());
        };
        let Some(common) = self.common.take() else {
            return Err("Missing VulkanCommon".to_string());
        };
        let (descriptor_set_layout, pipeline_layout, pipeline) = self.pipeline_handles;
        let images_in_flight = vec![None; swapchain_images.len()];
        Ok(PreviewPipeline {
            common,
            instance,
            pdevice,
            swapchain_loader,
            swapchain,
            swapchain_images,
            swapchain_image_views: std::mem::take(&mut self.swapchain_image_views),
            swapchain_extent,
            pipeline_layout,
            pipeline,
            descriptor_set_layout,
            film_grade_descriptor_sets: std::mem::replace(
                &mut self.film_grade_descriptor_sets,
                [vk::DescriptorSet::null(); MAX_FRAMES_IN_FLIGHT],
            ),
            command_pool: self.command_pool,
            command_buffers,
            image_available_semaphores: std::mem::take(&mut self.image_available_semaphores),
            render_finished_semaphores: std::mem::take(&mut self.render_finished_semaphores),
            in_flight_fences: std::mem::take(&mut self.in_flight_fences),
            images_in_flight,
            current_frame: 0,
            queue,
            queue_family_index: self.queue_family_index,
            ahb_fn,
            intermediate_images,
            ycbcr_rgba_images,
            blur_resources: None,
            ahb_cache: AhbImportCache::new(),
            active_lut_source: None,
            active_lut_cache_index: None,
            last_synced_lut_gens: None,
            lut_image_cache: std::collections::VecDeque::new(),
            lut_staging_buffer: None,
            cached_live_recipe: None,
            cached_packed_adv_color: None,
            cached_slot_ubo_keys: [None; MAX_FRAMES_IN_FLIGHT],
            cached_slot_adv_color_gens: [None; MAX_FRAMES_IN_FLIGHT],
            cached_slot_fg_descs: [None; MAX_FRAMES_IN_FLIGHT],
            cached_slot_ycbcr_descs: [None; MAX_FRAMES_IN_FLIGHT],
            cached_slot_blur_h_descs: [None; MAX_FRAMES_IN_FLIGHT],
            ycbcr_pipeline: vk::Pipeline::null(),
            ycbcr_pipeline_layout: vk::PipelineLayout::null(),
            ycbcr_descriptor_set_layout: vk::DescriptorSetLayout::null(),
            ycbcr_descriptor_sets: [vk::DescriptorSet::null(); MAX_FRAMES_IN_FLIGHT],
            current_external_format: None,
            ycbcr_conversion: vk::SamplerYcbcrConversion::null(),
            ycbcr_sampler: vk::Sampler::null(),
            pipeline_cache: std::sync::Arc::new(std::sync::Mutex::new(
                std::collections::HashMap::new(),
            )),
            pipeline_compile_lock: std::sync::Arc::new(std::sync::Mutex::new(())),
            last_specialized_pipeline: None,
            warmup_cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            warmup_started: false,
            warmup_thread: None,
            perf_stats: super::PreviewPerfStats::default(),
            _surface_guard: crate::workload_priority::VulkanPreviewSurfaceGuard::enter(),
            frame_data: std::array::from_fn(|_| None),
            film_sim_buffers: std::mem::replace(
                &mut self.film_sim_buffers,
                std::array::from_fn(|_| None),
            ),
            adv_color_buffers: std::mem::replace(
                &mut self.adv_color_buffers,
                std::array::from_fn(|_| None),
            ),
        })
    }
}

impl Drop for PreviewPipelineInitGuard {
    fn drop(&mut self) {
        let Some(common) = self.common.take() else {
            return;
        };
        let device = &common.device;
        // SAFETY: All handles belong to `device` and were never submitted; destroy children first.
        unsafe {
            for buf in self.film_sim_buffers.iter_mut().filter_map(Option::take) {
                buf.destroy(device);
            }
            for buf in self.adv_color_buffers.iter_mut().filter_map(Option::take) {
                buf.destroy(device);
            }
            for fence in self.in_flight_fences.drain(..) {
                device.destroy_fence(fence, None);
            }
            for sem in self
                .image_available_semaphores
                .drain(..)
                .chain(self.render_finished_semaphores.drain(..))
            {
                device.destroy_semaphore(sem, None);
            }
            if self.command_pool != vk::CommandPool::null() {
                device.destroy_command_pool(self.command_pool, None);
            }
            PreviewPipeline::free_persistent_descriptor_sets(
                device,
                common.descriptor_pool,
                &mut self.film_grade_descriptor_sets,
                "film_grade",
            );
            let (dsl, layout, pipeline) = self.pipeline_handles;
            destroy_compute_pipeline_triple(device, dsl, layout, pipeline);
            for imgs in self
                .ycbcr_rgba_images
                .take()
                .into_iter()
                .chain(self.intermediate_images.take())
            {
                for img in imgs {
                    img.destroy(device);
                }
            }
            for view in self.swapchain_image_views.drain(..) {
                device.destroy_image_view(view, None);
            }
            if let Some((loader, swapchain)) = self.swapchain.take() {
                loader.destroy_swapchain(swapchain, None);
            }
            common.destroy();
        }
    }
}

pub(super) fn allocate_frame_image_pair(
    instance: &ash::Instance,
    pdevice: vk::PhysicalDevice,
    device: &Device,
    extent: vk::Extent2D,
    format: vk::Format,
    usage: vk::ImageUsageFlags,
) -> Result<[GpuImage2D; MAX_FRAMES_IN_FLIGHT], String> {
    let img0 = GpuImage2D::new(
        instance,
        pdevice,
        device,
        extent.width,
        extent.height,
        format,
        usage,
    )?;
    let img1 = match GpuImage2D::new(
        instance,
        pdevice,
        device,
        extent.width,
        extent.height,
        format,
        usage,
    ) {
        Ok(img) => img,
        Err(err) => {
            img0.destroy(device);
            return Err(err);
        }
    };
    Ok([img0, img1])
}

impl PreviewPipeline {
    pub(super) fn create_swapchain(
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
            .find(|f| {
                f.format == vk::Format::R8G8B8A8_UNORM
                    && f.color_space == vk::ColorSpaceKHR::SRGB_NONLINEAR
            })
            .or_else(|| {
                swapchain_support
                    .formats
                    .iter()
                    .find(|f| f.format == vk::Format::R8G8B8A8_UNORM)
            })
            .copied()
            .unwrap_or(first_format);
        if !swapchain_support
            .capabilities
            .supported_usage_flags
            .contains(vk::ImageUsageFlags::TRANSFER_DST)
        {
            return Err("Swapchain surface does not support TRANSFER_DST image usage".to_string());
        }
        let composite_alpha = [
            vk::CompositeAlphaFlagsKHR::OPAQUE,
            vk::CompositeAlphaFlagsKHR::INHERIT,
            vk::CompositeAlphaFlagsKHR::PRE_MULTIPLIED,
            vk::CompositeAlphaFlagsKHR::POST_MULTIPLIED,
        ]
        .into_iter()
        .find(|&flag| {
            swapchain_support
                .capabilities
                .supported_composite_alpha
                .contains(flag)
        })
        .ok_or_else(|| "Swapchain supports no recognized composite_alpha mode".to_string())?;
        let extent = swapchain_support.capabilities.current_extent;
        if extent.width == 0
            || extent.height == 0
            || extent.width == u32::MAX
            || extent.height == u32::MAX
        {
            return Err(format!(
                "Invalid swapchain extent {}x{}",
                extent.width, extent.height
            ));
        }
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
            .composite_alpha(composite_alpha)
            .present_mode(vk::PresentModeKHR::FIFO)
            .clipped(true);

        // SAFETY: Valid swapchain create info on `device` and `surface`.
        let swapchain = unsafe {
            swapchain_loader
                .create_swapchain(&swapchain_create_info, None)
                .map_err(|e| format!("Failed to create swapchain: {e:?}"))?
        };

        let ahb_fn =
            ash::android::external_memory_android_hardware_buffer::DeviceFn::load(|name| {
                // SAFETY: Instance handle is valid; transmuting the loaded Vulkan proc address.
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

    pub(super) fn create_image_views(
        device: &Device,
        swapchain_loader: &ash::khr::swapchain::Device,
        swapchain: vk::SwapchainKHR,
        surface_format: vk::SurfaceFormatKHR,
    ) -> Result<(Vec<vk::Image>, Vec<vk::ImageView>), String> {
        // SAFETY: Swapchain was just created successfully.
        let swapchain_images = unsafe {
            swapchain_loader
                .get_swapchain_images(swapchain)
                .map_err(|e| format!("Failed to get swapchain images: {e:?}"))?
        };

        let mut views = Vec::with_capacity(swapchain_images.len());
        for &image in &swapchain_images {
            let view_info = vk::ImageViewCreateInfo::default()
                .image(image)
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(surface_format.format)
                .subresource_range(crate::vulkan::memory::SINGLE_COLOR_LAYER_RANGE);
            // SAFETY: Valid image handle and view creation info; prior views destroyed on failure.
            match unsafe { device.create_image_view(&view_info, None) } {
                Ok(v) => views.push(v),
                Err(e) => {
                    for created in views {
                        // SAFETY: Created above on `device` and never used.
                        unsafe { device.destroy_image_view(created, None) };
                    }
                    return Err(format!("Failed to create swapchain image view: {e:?}"));
                }
            }
        }
        Ok((swapchain_images, views))
    }

    /// Creates a new preview renderer backed by a Vulkan swapchain with double-buffered `RGBA16F`
    /// intermediate images matching `film_grade_image.tmpl.wgsl`.
    ///
    /// # Errors
    ///
    /// Returns an error if swapchain, pipeline, or per-frame resource creation fails.
    pub fn new(
        entry: &ash::Entry,
        instance: &ash::Instance,
        device: &Device,
        pdevice: vk::PhysicalDevice,
        surface: vk::SurfaceKHR,
        queue_family_index: u32,
    ) -> Result<Self, String> {
        let mut init = PreviewPipelineInitGuard::new(crate::vulkan::common::VulkanCommon::new(
            instance, pdevice, device,
        )?);
        let SwapchainBundle {
            swapchain,
            loader: swapchain_loader,
            surface_format,
            extent,
            ahb_fn,
        } = Self::create_swapchain(entry, instance, device, pdevice, surface)?;
        init.swapchain = Some((swapchain_loader, swapchain));

        let (swapchain_images, swapchain_image_views) = {
            let (loader_ref, sc) = init
                .swapchain
                .as_ref()
                .ok_or_else(|| "Missing swapchain during PreviewPipeline init".to_string())?;
            Self::create_image_views(device, loader_ref, *sc, surface_format)?
        };
        init.swapchain_image_views = swapchain_image_views;
        init.intermediate_images = Some(allocate_frame_image_pair(
            instance,
            pdevice,
            device,
            extent,
            PREVIEW_INTERMEDIATE_FORMAT,
            vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::TRANSFER_SRC,
        )?);
        init.ycbcr_rgba_images = Some(allocate_frame_image_pair(
            instance,
            pdevice,
            device,
            extent,
            PREVIEW_YCBCR_RGBA_FORMAT,
            vk::ImageUsageFlags::STORAGE
                | vk::ImageUsageFlags::SAMPLED
                | vk::ImageUsageFlags::TRANSFER_SRC,
        )?);

        let descriptor_pool = init.common_ref()?.descriptor_pool;
        init.pipeline_handles = Self::create_preview_pipeline(device)?;
        // SAFETY: `init.pipeline_handles.0` and `descriptor_pool` were created above on `device`.
        init.film_grade_descriptor_sets = unsafe {
            Self::allocate_persistent_descriptor_sets(
                device,
                descriptor_pool,
                init.pipeline_handles.0,
                "film_grade",
            )?
        };

        // SAFETY: Queue family was verified with compute, graphics, and present support on `device`.
        let queue = unsafe { device.get_device_queue(queue_family_index, 0) };
        let command_buffers = init.init_frame_sync_objects(
            instance,
            pdevice,
            queue_family_index,
            swapchain_images.len(),
        )?;
        init.into_pipeline(
            (instance.clone(), pdevice, queue),
            (swapchain_images, extent, ahb_fn),
            command_buffers,
        )
    }

    pub(super) fn create_preview_pipeline(
        device: &Device,
    ) -> Result<(vk::DescriptorSetLayout, vk::PipelineLayout, vk::Pipeline), String> {
        use crate::vulkan::shader_bindings::film_grade_image_preview as fg;
        struct PartialPipelineGuard<'a> {
            device: &'a Device,
            dsl: vk::DescriptorSetLayout,
            layout: vk::PipelineLayout,
        }
        impl Drop for PartialPipelineGuard<'_> {
            fn drop(&mut self) {
                // SAFETY: Partial handles were never submitted and belong to `self.device`.
                unsafe {
                    destroy_compute_pipeline_triple(
                        self.device,
                        self.dsl,
                        self.layout,
                        vk::Pipeline::null(),
                    );
                }
            }
        }
        let bind = |binding, ty| {
            vk::DescriptorSetLayoutBinding::default()
                .binding(binding)
                .descriptor_type(ty)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
        };
        let bindings = [
            bind(fg::INPUT_TEX, vk::DescriptorType::SAMPLED_IMAGE),
            bind(fg::OUTPUT_TEX, vk::DescriptorType::STORAGE_IMAGE),
            bind(fg::LUT_TEX, vk::DescriptorType::SAMPLED_IMAGE),
            bind(fg::LUT_SAMP, vk::DescriptorType::SAMPLER),
            bind(fg::BLURRED_TEX, vk::DescriptorType::SAMPLED_IMAGE),
            bind(fg::FILM_SIM, vk::DescriptorType::UNIFORM_BUFFER),
            bind(fg::INPUT_SAMP, vk::DescriptorType::SAMPLER),
            bind(fg::ADV_COLOR_WORDS, vk::DescriptorType::STORAGE_BUFFER),
        ];
        // SAFETY: Valid device and descriptor set layout create info; `guard` cleans up on error.
        let dsl = unsafe {
            device
                .create_descriptor_set_layout(
                    &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
                    None,
                )
                .map_err(|e| format!("Failed to create descriptor set layout: {e:?}"))?
        };
        let mut guard = PartialPipelineGuard {
            device,
            dsl,
            layout: vk::PipelineLayout::null(),
        };
        let push_constant_size = u32::try_from(size_of::<PushConstants>())
            .map_err(|e| format!("PushConstants size overflowed u32: {e}"))?;
        let push_constant_ranges = [vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::COMPUTE)
            .offset(0)
            .size(push_constant_size)];
        let layouts = [guard.dsl];
        // SAFETY: Valid device, descriptor set layout, and push constant ranges.
        guard.layout = unsafe {
            device
                .create_pipeline_layout(
                    &vk::PipelineLayoutCreateInfo::default()
                        .set_layouts(&layouts)
                        .push_constant_ranges(&push_constant_ranges),
                    None,
                )
                .map_err(|e| format!("Failed to create pipeline layout: {e:?}"))?
        };
        // Only specialized `film_grade` compute pipelines are ever bound at dispatch time
        // (`get_or_create_specialized_pipeline`); skipping the unspecialized pipeline avoids two
        // redundant Mali-G710 SPIR-V compiles during cold start and surface recreation.
        let (dsl, layout) = (guard.dsl, guard.layout);
        guard.dsl = vk::DescriptorSetLayout::null();
        guard.layout = vk::PipelineLayout::null();
        Ok((dsl, layout, vk::Pipeline::null()))
    }
}
