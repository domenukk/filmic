use ash::vk;

#[cfg(target_os = "android")]
use crate::vulkan::engine::VulkanEngine;
#[cfg(target_os = "android")]
use crate::vulkan::pipeline::GPU_FENCE_TIMEOUT_NS;
#[cfg(target_os = "android")]
use crate::vulkan::preview::PreviewPipeline;

/// Manages a secondary Vulkan swapchain for writing frames to a video encoder surface.
/// This allows the GPU to blit the film-graded output to the encoder without any CPU involvement.
#[cfg(target_os = "android")]
struct CommandBufferGuard<'a> {
    device: &'a ash::Device,
    pool: vk::CommandPool,
    cmd: vk::CommandBuffer,
}

impl<'a> Drop for CommandBufferGuard<'a> {
    fn drop(&mut self) {
        // SAFETY: The command buffer was allocated from this pool by the owning
        // EncoderSurface and is no longer in use (the queue has been flushed).
        unsafe {
            self.device.free_command_buffers(self.pool, &[self.cmd]);
        }
    }
}

#[cfg(target_os = "android")]
pub struct NativeWindowGuard(pub *mut ndk_sys::ANativeWindow);

// SAFETY: `ANativeWindow` is reference-counted (`ANativeWindow_acquire`/`ANativeWindow_release`)
// and only accessed while holding the global `VULKAN_CONTEXT` mutex.
#[cfg(target_os = "android")]
unsafe impl Send for NativeWindowGuard {}

// SAFETY: Access to `NativeWindowGuard` is serialized through the `VULKAN_CONTEXT` mutex.
#[cfg(target_os = "android")]
unsafe impl Sync for NativeWindowGuard {}

#[cfg(target_os = "android")]
impl Drop for NativeWindowGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Pointer is non-null (checked above) and was obtained from JNI.
            unsafe {
                ndk_sys::ANativeWindow_release(self.0);
            }
        }
    }
}

#[cfg(target_os = "android")]
impl std::fmt::Debug for NativeWindowGuard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("NativeWindowGuard")
            .field(&format_args!("{:p}", self.0))
            .finish()
    }
}

#[cfg(target_os = "android")]
pub struct EncoderSurface {
    surface: vk::SurfaceKHR,
    window_guard: NativeWindowGuard,
    swapchain: vk::SwapchainKHR,
    swapchain_loader: ash::khr::swapchain::Device,
    swapchain_images: Vec<vk::Image>,
    extent: vk::Extent2D,
    fence: vk::Fence,
    acquire_semaphore: vk::Semaphore,
}

#[cfg(target_os = "android")]
impl std::fmt::Debug for EncoderSurface {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EncoderSurface")
            .field("window_guard", &self.window_guard)
            .field("extent", &self.extent)
            .finish()
    }
}

#[cfg(target_os = "android")]
impl EncoderSurface {
    /// Creates a new encoder surface backed by its own Vulkan swapchain.
    ///
    /// # Errors
    ///
    /// Returns an error if swapchain, fence, or semaphore creation fails.
    pub fn new(
        entry: &ash::Entry,
        instance: &ash::Instance,
        device: &ash::Device,
        pdevice: vk::PhysicalDevice,
        surface: vk::SurfaceKHR,
        window_guard: NativeWindowGuard,
    ) -> Result<Self, String> {
        let surface_loader = ash::khr::surface::Instance::new(entry, instance);
        let swapchain_support =
            crate::vulkan::swapchain::query_swapchain_support(&surface_loader, surface, pdevice)?;

        let surface_format = swapchain_support
            .formats
            .iter()
            .find(|f| f.format == vk::Format::R8G8B8A8_UNORM)
            .copied()
            .or_else(|| swapchain_support.formats.first().copied())
            .ok_or_else(|| "No Vulkan swapchain surface formats available".to_string())?;
        let extent = swapchain_support.capabilities.current_extent;

        let caps = &swapchain_support.capabilities;
        let mut image_count = caps.min_image_count + 1;
        if caps.max_image_count > 0 {
            image_count = image_count.min(caps.max_image_count);
        }

        let swapchain_loader = ash::khr::swapchain::Device::new(instance, device);

        let swapchain_create_info = vk::SwapchainCreateInfoKHR::default()
            .surface(surface)
            .min_image_count(image_count)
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
                .map_err(|e| format!("Failed to create encoder swapchain: {:?}", e))?
        };

        // SAFETY: Swapchain was just created successfully above.
        let swapchain_images = unsafe {
            swapchain_loader
                .get_swapchain_images(swapchain)
                .map_err(|e| {
                    swapchain_loader.destroy_swapchain(swapchain, None);
                    format!("Failed to get encoder swapchain images: {:?}", e)
                })?
        };

        let fence_info = vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED);
        // SAFETY: Valid device handle and create info.
        let fence = match unsafe { device.create_fence(&fence_info, None) } {
            Ok(f) => f,
            Err(e) => {
                // SAFETY: Swapchain was created above and must be cleaned up on error.
                unsafe { swapchain_loader.destroy_swapchain(swapchain, None) };
                return Err(format!("Failed to create encoder fence: {:?}", e));
            }
        };

        let semaphore_info = vk::SemaphoreCreateInfo::default();
        // SAFETY: Valid device handle and create info.
        let acquire_semaphore = match unsafe { device.create_semaphore(&semaphore_info, None) } {
            Ok(s) => s,
            Err(e) => {
                // SAFETY: Cleaning up previously created resources on error.
                unsafe {
                    device.destroy_fence(fence, None);
                    swapchain_loader.destroy_swapchain(swapchain, None);
                }
                return Err(format!("Failed to create encoder semaphore: {:?}", e));
            }
        };

        Ok(Self {
            surface,
            window_guard,
            swapchain,
            swapchain_loader,
            swapchain_images,
            extent,
            fence,
            acquire_semaphore,
        })
    }

    /// Blits the source image (from the preview pipeline) to the encoder swapchain.
    ///
    /// # Safety
    /// Must be called within a valid Vulkan command recording context.
    /// `source_image` must be in TRANSFER_SRC_OPTIMAL layout.

    pub unsafe fn blit_frame(
        &mut self,
        device: &ash::Device,
        queue: vk::Queue,
        command_pool: vk::CommandPool,
        source_image: vk::Image,
        source_width: u32,
        source_height: u32,
    ) -> Result<(), String> {
        // SAFETY: Fence handle is valid and was created by this device.
        unsafe {
            device
                .wait_for_fences(&[self.fence], true, GPU_FENCE_TIMEOUT_NS)
                .map_err(|e| format!("Failed to wait for encoder fence: {:?}", e))?;
            device
                .reset_fences(&[self.fence])
                .map_err(|e| format!("Failed to reset encoder fence: {:?}", e))?;
        }

        // SAFETY: Swapchain, semaphore, and device handles are valid.
        let (image_index, _) = match unsafe {
            self.swapchain_loader.acquire_next_image(
                self.swapchain,
                u64::MAX,
                self.acquire_semaphore,
                vk::Fence::null(),
            )
        } {
            Ok(result) => result,
            Err(vk::Result::ERROR_OUT_OF_DATE_KHR) | Err(vk::Result::ERROR_SURFACE_LOST_KHR) => {
                return Ok(());
            }
            Err(e) => {
                return Err(format!(
                    "Failed to acquire encoder swapchain image: {:?}",
                    e
                ));
            }
        };

        let alloc_info = vk::CommandBufferAllocateInfo::default()
            .command_pool(command_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);
        // SAFETY: Valid device, command pool, and allocation info.
        let cmd = unsafe {
            device
                .allocate_command_buffers(&alloc_info)
                .map_err(|e| format!("Failed to allocate encoder cmd buffer: {:?}", e))?[0]
        };
        let _cmd_guard = CommandBufferGuard {
            device,
            pool: command_pool,
            cmd,
        };

        let begin_info = vk::CommandBufferBeginInfo::default()
            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
        // SAFETY: Command buffer was just allocated and is in initial state.
        unsafe {
            device
                .begin_command_buffer(cmd, &begin_info)
                .map_err(|e| format!("Failed to begin encoder cmd buffer: {:?}", e))?;
        }

        // Transition encoder swapchain image to TRANSFER_DST
        let barrier_dst = vk::ImageMemoryBarrier::default()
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

        // Transition source image to TRANSFER_SRC
        let barrier_src = vk::ImageMemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::SHADER_WRITE)
            .dst_access_mask(vk::AccessFlags::TRANSFER_READ)
            .old_layout(vk::ImageLayout::GENERAL)
            .new_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
            .image(source_image)
            .subresource_range(vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            });

        // SAFETY: Command buffer is recording and all image handles are valid.
        unsafe {
            device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[barrier_src, barrier_dst],
            );
        }

        let blit_region = vk::ImageBlit::default()
            .src_subresource(vk::ImageSubresourceLayers {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                mip_level: 0,
                base_array_layer: 0,
                layer_count: 1,
            })
            .src_offsets([
                vk::Offset3D { x: 0, y: 0, z: 0 },
                vk::Offset3D {
                    x: source_width as i32,
                    y: source_height as i32,
                    z: 1,
                },
            ])
            .dst_subresource(vk::ImageSubresourceLayers {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                mip_level: 0,
                base_array_layer: 0,
                layer_count: 1,
            })
            .dst_offsets([
                vk::Offset3D { x: 0, y: 0, z: 0 },
                vk::Offset3D {
                    x: self.extent.width as i32,
                    y: self.extent.height as i32,
                    z: 1,
                },
            ]);

        // SAFETY: Command buffer is recording; source and destination images are in the correct layouts.
        unsafe {
            device.cmd_blit_image(
                cmd,
                source_image,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                self.swapchain_images[image_index as usize],
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &[blit_region],
                vk::Filter::LINEAR,
            );
        }

        // Transition encoder image to PRESENT_SRC and source back to GENERAL
        let barrier_present = vk::ImageMemoryBarrier::default()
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

        let barrier_src_back = vk::ImageMemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::TRANSFER_READ)
            .dst_access_mask(vk::AccessFlags::empty())
            .old_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL)
            .new_layout(vk::ImageLayout::GENERAL)
            .image(source_image)
            .subresource_range(vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            });

        // SAFETY: Command buffer is recording; all handles are valid. Queue is idle after fence wait.
        unsafe {
            device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[barrier_present, barrier_src_back],
            );

            device
                .end_command_buffer(cmd)
                .map_err(|e| format!("Failed to end encoder cmd buffer: {:?}", e))?;

            let cmdbufs = [cmd];
            let wait_semaphores = [self.acquire_semaphore];
            let wait_stages = [vk::PipelineStageFlags::TRANSFER];
            let submit_info = vk::SubmitInfo::default()
                .wait_semaphores(&wait_semaphores)
                .wait_dst_stage_mask(&wait_stages)
                .command_buffers(&cmdbufs);

            device
                .queue_submit(queue, &[submit_info], self.fence)
                .map_err(|e| format!("Failed to submit encoder queue: {:?}", e))?;

            let swapchains = [self.swapchain];
            let image_indices = [image_index];
            let present_info = vk::PresentInfoKHR::default()
                .swapchains(&swapchains)
                .image_indices(&image_indices);

            let present_res = self.swapchain_loader.queue_present(queue, &present_info);

            // Wait for completion so we can free the command buffer safely
            device
                .wait_for_fences(&[self.fence], true, GPU_FENCE_TIMEOUT_NS)
                .map_err(|e| format!("Failed to wait for encoder submit: {:?}", e))?;

            if let Err(e) = present_res
                && e != vk::Result::ERROR_OUT_OF_DATE_KHR
                && e != vk::Result::SUBOPTIMAL_KHR
                && e != vk::Result::ERROR_SURFACE_LOST_KHR
            {
                return Err(format!(
                    "Failed to present encoder swapchain image: {:?}",
                    e
                ));
            }
        }

        Ok(())
    }

    /// # Safety
    /// Destroys Vulkan resources. Must only be called when the device is idle.
    pub unsafe fn destroy(
        self,
        entry: &ash::Entry,
        instance: &ash::Instance,
        device: &ash::Device,
    ) {
        // SAFETY: All handles are valid. device_wait_idle ensures no in-flight work.
        unsafe {
            if let Err(e) = device.device_wait_idle() {
                let msg =
                    std::ffi::CString::new(format!("device_wait_idle failed in destroy: {:?}", e))
                        .unwrap_or_default();
                ndk_sys::__android_log_print(
                    ndk_sys::android_LogPriority::ANDROID_LOG_WARN.0 as _, // WARN
                    c"RustFilmic".as_ptr(),
                    msg.as_ptr(),
                );
            }
            device.destroy_semaphore(self.acquire_semaphore, None);
            device.destroy_fence(self.fence, None);
            self.swapchain_loader
                .destroy_swapchain(self.swapchain, None);
            let surface_loader = ash::khr::surface::Instance::new(entry, instance);
            surface_loader.destroy_surface(self.surface, None);
        }
    }
}

pub struct VulkanContext {
    engine: VulkanEngine,
    surface: vk::SurfaceKHR,
    window_guard: NativeWindowGuard,
    device: ash::Device,
    preview_pipeline: Option<PreviewPipeline>,
    gpu_pipeline: Option<crate::vulkan::gpu_pipeline::GpuPipeline>,
    command_pool: vk::CommandPool,
    queue: vk::Queue,
    encoder_surface: Option<EncoderSurface>,
    thermal_throttled: bool,
    render_count: u64,
}

impl std::fmt::Debug for VulkanContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VulkanContext")
            .field("engine", &self.engine)
            .field("surface", &self.surface)
            .field("window_guard", &self.window_guard)
            .field("command_pool", &self.command_pool)
            .field("queue", &self.queue)
            .field("has_encoder", &self.encoder_surface.is_some())
            .field("thermal_throttled", &self.thermal_throttled)
            .field("render_count", &self.render_count)
            .finish()
    }
}

#[cfg(target_os = "android")]
impl VulkanContext {
    /// Creates a new [`VulkanContext`] from an Android native window.
    ///
    /// Initialises the Vulkan instance, device, queues, and optionally the
    /// preview and offline GPU pipelines.
    ///
    /// # Errors
    ///
    /// Returns an error if Vulkan instance/device creation or surface setup fails.
    pub fn new<'local>(
        _env: &mut jni::JNIEnv<'local>,
        window_guard: NativeWindowGuard,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let window_ptr = window_guard.0;
        let engine = VulkanEngine::new()?;
        // SAFETY: Tag and format string are valid C string literals.
        unsafe {
            ndk_sys::__android_log_print(
                ndk_sys::android_LogPriority::ANDROID_LOG_ERROR.0 as _,
                c"RustFilmic".as_ptr(),
                c"VulkanEngine created".as_ptr(),
            );
        }

        let android_surface_create_info =
            vk::AndroidSurfaceCreateInfoKHR::default().window(window_ptr as *mut _);

        let android_surface_loader =
            ash::khr::android_surface::Instance::new(&engine.entry, &engine.instance);
        // SAFETY: Instance and native window pointer are valid.
        let surface = unsafe {
            android_surface_loader.create_android_surface(&android_surface_create_info, None)?
        };
        // SAFETY: Tag and format string are valid C string literals.
        unsafe {
            ndk_sys::__android_log_print(
                ndk_sys::android_LogPriority::ANDROID_LOG_ERROR.0 as _,
                c"RustFilmic".as_ptr(),
                c"Surface created".as_ptr(),
            );
        }

        let (physical_device, _) = engine.pick_physical_device()?;

        let queue_family_index =
            find_compute_graphics_queue_family(&engine.instance, physical_device)?;
        let queue_priorities = [1.0];
        let queue_create_info = vk::DeviceQueueCreateInfo::default()
            .queue_family_index(queue_family_index)
            .queue_priorities(&queue_priorities);

        let device_extension_names = [
            ash::khr::swapchain::NAME.as_ptr(),
            ash::android::external_memory_android_hardware_buffer::NAME.as_ptr(),
            c"VK_EXT_queue_family_foreign".as_ptr(),
            c"VK_KHR_external_memory".as_ptr(),
            c"VK_KHR_sampler_ycbcr_conversion".as_ptr(),
        ];

        let mut features11 =
            vk::PhysicalDeviceVulkan11Features::default().sampler_ycbcr_conversion(true);

        let device_create_info = vk::DeviceCreateInfo::default()
            .queue_create_infos(std::slice::from_ref(&queue_create_info))
            .enabled_extension_names(&device_extension_names)
            .push_next(&mut features11);

        // SAFETY: Instance, physical device, and create info are valid.
        let device = unsafe {
            engine
                .instance
                .create_device(physical_device, &device_create_info, None)?
        };

        let pool_info = vk::CommandPoolCreateInfo::default()
            .queue_family_index(queue_family_index)
            .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
        // SAFETY: Device and queue family index are valid.
        let command_pool = unsafe { device.create_command_pool(&pool_info, None)? };
        // SAFETY: Queue family and index are within valid ranges.
        let queue = unsafe { device.get_device_queue(queue_family_index, 0) };

        let preview_pipeline = match PreviewPipeline::new(
            &engine.entry,
            &engine.instance,
            &device,
            physical_device,
            surface,
        ) {
            Ok(pipeline) => Some(pipeline),
            Err(e) => {
                log::warn!(
                    "PreviewPipeline initialization failed (continuing without swapchain preview): {e}"
                );
                None
            }
        };

        let gpu_pipeline = match crate::vulkan::gpu_pipeline::GpuPipeline::new(
            &engine.instance,
            physical_device,
            &device,
        ) {
            Ok(pipeline) => Some(pipeline),
            Err(e) => {
                log::warn!(
                    "GpuPipeline initialization failed (continuing without compute pipeline): {e}"
                );
                None
            }
        };

        Ok(Self {
            engine,
            surface,
            window_guard,
            device,
            preview_pipeline,
            gpu_pipeline,
            command_pool,
            queue,
            encoder_surface: None,
            thermal_throttled: false,
            render_count: 0,
        })
    }

    /// Binds a video encoder surface. The preview pipeline will blit frames to it.
    ///
    /// # Safety
    /// `window_ptr` must be a valid ANativeWindow pointer from the encoder's input surface.
    pub unsafe fn bind_encoder_surface(
        &mut self,
        window_guard: NativeWindowGuard,
    ) -> Result<(), String> {
        // Remove any existing encoder surface first
        self.unbind_encoder_surface();

        let android_surface_create_info =
            vk::AndroidSurfaceCreateInfoKHR::default().window(window_guard.0 as *mut _);

        let android_surface_loader =
            ash::khr::android_surface::Instance::new(&self.engine.entry, &self.engine.instance);
        // SAFETY: Instance and native window pointer are valid.
        let enc_surface = unsafe {
            android_surface_loader
                .create_android_surface(&android_surface_create_info, None)
                .map_err(|e| format!("Failed to create encoder VkSurface: {:?}", e))?
        };

        let (pdevice, _) = self.engine.pick_physical_device().map_err(|e| {
            let surface_loader =
                ash::khr::surface::Instance::new(&self.engine.entry, &self.engine.instance);
            // SAFETY: Surface was just created and must be cleaned up on error.
            unsafe { surface_loader.destroy_surface(enc_surface, None) };
            format!("Failed to pick physical device: {:?}", e)
        })?;

        let encoder = match EncoderSurface::new(
            &self.engine.entry,
            &self.engine.instance,
            &self.device,
            pdevice,
            enc_surface,
            window_guard,
        ) {
            Ok(e) => e,
            Err(err) => {
                let surface_loader =
                    ash::khr::surface::Instance::new(&self.engine.entry, &self.engine.instance);
                // SAFETY: Surface must be cleaned up since EncoderSurface creation failed.
                unsafe { surface_loader.destroy_surface(enc_surface, None) };
                return Err(err);
            }
        };

        // SAFETY: Tag and format arguments are valid C strings.
        unsafe {
            let msg = std::ffi::CString::new(format!(
                "Encoder surface bound ({}x{})",
                encoder.extent.width, encoder.extent.height
            ))
            .unwrap_or_default();
            ndk_sys::__android_log_print(
                ndk_sys::android_LogPriority::ANDROID_LOG_ERROR.0 as _,
                c"RustFilmic".as_ptr(),
                msg.as_ptr(),
            );
        }

        self.encoder_surface = Some(encoder);
        Ok(())
    }

    /// Unbinds and destroys the video encoder surface.
    pub fn unbind_encoder_surface(&mut self) {
        if let Some(encoder) = self.encoder_surface.take() {
            // SAFETY: We destroy the encoder surface resources; the device is synced in destroy().
            unsafe {
                encoder.destroy(&self.engine.entry, &self.engine.instance, &self.device);
            }
            // SAFETY: Tag and format string are valid C string literals.
            unsafe {
                ndk_sys::__android_log_print(
                    ndk_sys::android_LogPriority::ANDROID_LOG_ERROR.0 as _,
                    c"RustFilmic".as_ptr(),
                    c"Encoder surface unbound".as_ptr(),
                );
            }
        }
    }

    /// Renders a preview frame and optionally blits to the encoder surface.
    ///
    /// # Safety
    /// `ahb_ptr` must be a valid pointer to an AHardwareBuffer.
    pub unsafe fn render_preview_frame(
        &mut self,
        ahb_ptr: *mut ndk_sys::AHardwareBuffer,
        _width: u32,
        _height: u32,
    ) -> Result<(), String> {
        self.render_count += 1;

        if self.thermal_throttled && self.render_count % 2 == 0 {
            // Skip frame blitting completely under thermal severe to save 50% GPU load
            // SAFETY: Tag and format string are valid C string literals.
            unsafe {
                ndk_sys::__android_log_print(
                    ndk_sys::android_LogPriority::ANDROID_LOG_WARN.0 as _, // WARN
                    c"RustFilmic".as_ptr(),
                    c"Thermal throttled: dropping viewfinder frame to reduce heat".as_ptr(),
                );
            }
            return Ok(());
        }

        if let Some(pipeline) = &mut self.preview_pipeline {
            // SAFETY: The caller guarantees that `ahb_ptr` is valid.
            unsafe {
                pipeline.render(ahb_ptr, None, self.thermal_throttled)?;
            }

            // If an encoder surface is bound, also blit the intermediate image to it.
            if self.encoder_surface.is_some() {
                let intermediate_image = pipeline.intermediate_image();
                let intermediate_width = pipeline.intermediate_width();
                let intermediate_height = pipeline.intermediate_height();

                // SAFETY: We own the encoder surface and the intermediate image is valid.
                if let Some(encoder) = &mut self.encoder_surface {
                    if let Err(e) = unsafe {
                        encoder.blit_frame(
                            &self.device,
                            self.queue,
                            self.command_pool,
                            intermediate_image,
                            intermediate_width,
                            intermediate_height,
                        )
                    } {
                        // Log but don't fail the preview render for encoder errors
                        // SAFETY: Tag and format arguments are valid C strings.
                        unsafe {
                            let msg = std::ffi::CString::new(format!("Encoder blit failed: {}", e))
                                .unwrap_or_default();
                            ndk_sys::__android_log_print(
                                ndk_sys::android_LogPriority::ANDROID_LOG_WARN.0 as _, // WARN
                                c"RustFilmic".as_ptr(),
                                msg.as_ptr(),
                            );
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Processes a raw image offline through the GPU pipeline and returns JPEG bytes.
    ///
    /// Unlike the preview path, this allocates transient GPU resources per call
    /// and is intended for still-capture processing.
    ///
    /// # Errors
    ///
    /// Returns an error if the GPU pipeline is uninitialised, processing fails,
    /// or JPEG encoding fails.
    pub fn process_offline_capture(
        &mut self,
        raw_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &crate::recipe::FilmRecipe,
        quality: u8,
    ) -> Result<Vec<u8>, String> {
        if let Some(pipeline) = &self.gpu_pipeline {
            let (pdevice, _) = self
                .engine
                .pick_physical_device()
                .map_err(|e| format!("No physical device: {:?}", e))?;

            let ctx = crate::vulkan::memory::UploadContext {
                instance: &self.engine.instance,
                p_device: pdevice,
                device: &self.device,
                queue: self.queue,
                command_pool: self.command_pool,
            };

            let stock_id = crate::presets::FilmStockId::from_name(&recipe.film_stock);
            let lut_floats = crate::presets::resolve_active_lut_33(stock_id);
            let lut_dim = u32::try_from(crate::presets::SHADER_BUFFER_LUT_DIM)
                .map_err(|e| format!("Invalid LUT dimension: {e}"))?;
            let uploaded_lut = match lut_floats.as_deref() {
                Some(floats) if !floats.is_empty() => {
                    match pipeline.upload_lut_slice(floats, lut_dim) {
                        Ok(img) => Some(img),
                        Err(err) => {
                            log::warn!("Failed to upload active 3D LUT for offline capture: {err}");
                            None
                        }
                    }
                }
                _ => None,
            };

            let rgb_result = pipeline.process(
                &ctx,
                raw_bytes,
                width,
                height,
                recipe,
                uploaded_lut.as_ref(),
            );
            if let Some(lut_img) = uploaded_lut {
                lut_img.destroy(&self.device);
            }
            let rgb_pixels = rgb_result?;

            let buffer = crate::pipeline::RgbBuffer {
                width,
                height,
                pixels: rgb_pixels,
            };

            crate::pipeline::encode_jpeg(&buffer, quality)
                .map_err(|e| format!("JPEG encoding failed: {}", e))
        } else {
            Err("GpuPipeline is not initialized in VulkanContext".to_string())
        }
    }

    /// Enables or disables thermal throttling, which drops every other preview
    /// frame to reduce GPU load under thermal pressure.
    pub fn set_thermal_throttling(&mut self, throttled: bool) {
        self.thermal_throttled = throttled;
        // SAFETY: Tag and format arguments are valid C strings.
        unsafe {
            let msg = std::ffi::CString::new(format!("Thermal throttling set to: {}", throttled))
                .unwrap_or_default();
            ndk_sys::__android_log_print(
                ndk_sys::android_LogPriority::ANDROID_LOG_INFO.0 as _, // INFO
                c"RustFilmic".as_ptr(),
                msg.as_ptr(),
            );
        }
    }
}

#[cfg(target_os = "android")]
impl Drop for VulkanContext {
    fn drop(&mut self) {
        // Unbind encoder surface first
        self.unbind_encoder_surface();

        if let Some(pipeline) = self.gpu_pipeline.take() {
            pipeline.destroy();
        }
        self.preview_pipeline.take();

        // SAFETY: The handles are valid and owned by this context.
        unsafe {
            self.device.destroy_command_pool(self.command_pool, None);
            self.device.destroy_device(None);
            let surface_loader =
                ash::khr::surface::Instance::new(&self.engine.entry, &self.engine.instance);
            surface_loader.destroy_surface(self.surface, None);
        }
    }
}

/// Finds a queue family index that supports both COMPUTE and GRAPHICS operations.
///
/// # Errors
///
/// Returns an error if no suitable queue family is found on the physical device.
#[cfg(target_os = "android")]
fn find_compute_graphics_queue_family(
    instance: &ash::Instance,
    pdevice: vk::PhysicalDevice,
) -> Result<u32, Box<dyn std::error::Error>> {
    let required = vk::QueueFlags::COMPUTE | vk::QueueFlags::GRAPHICS;
    // SAFETY: The physical device handle is valid.
    let families = unsafe { instance.get_physical_device_queue_family_properties(pdevice) };
    for (index, props) in families.iter().enumerate() {
        if props.queue_flags.contains(required) {
            return Ok(u32::try_from(index)?);
        }
    }
    Err("No queue family with COMPUTE + GRAPHICS support found".into())
}
