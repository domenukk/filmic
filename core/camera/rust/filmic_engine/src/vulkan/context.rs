use ash::vk;

#[cfg(target_os = "android")]
use crate::vulkan::engine::VulkanEngine;
#[cfg(target_os = "android")]
use crate::vulkan::preview::PreviewPipeline;

pub struct VulkanContext {
    engine: VulkanEngine,
    surface: vk::SurfaceKHR,
    device: ash::Device,
    lut_image: Option<crate::vulkan::memory::GpuImage3D>,
    preview_pipeline: Option<PreviewPipeline>,
    gpu_pipeline: Option<crate::vulkan::gpu_pipeline::GpuPipeline>,
    command_pool: vk::CommandPool,
    queue: vk::Queue,
}

impl std::fmt::Debug for VulkanContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VulkanContext")
            .field("engine", &self.engine)
            .field("surface", &self.surface)
            .field("command_pool", &self.command_pool)
            .field("queue", &self.queue)
            .finish()
    }
}

#[cfg(target_os = "android")]
impl VulkanContext {
    pub fn new<'local>(
        _env: &mut jni::JNIEnv<'local>,
        window_ptr: *mut ndk_sys::ANativeWindow,
        matrix: Vec<f32>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let engine = VulkanEngine::new()?;
        unsafe {
            ndk_sys::__android_log_print(
                6,
                std::ffi::CString::new("RustFilmic").unwrap().as_ptr(),
                std::ffi::CString::new("VulkanEngine created")
                    .unwrap()
                    .as_ptr(),
            );
        }

        let android_surface_create_info =
            vk::AndroidSurfaceCreateInfoKHR::builder().window(window_ptr as *mut _);

        let android_surface_loader =
            ash::extensions::khr::AndroidSurface::new(&engine.entry, &engine.instance);
        let surface = unsafe {
            android_surface_loader.create_android_surface(&android_surface_create_info, None)?
        };
        unsafe {
            ndk_sys::__android_log_print(
                6,
                std::ffi::CString::new("RustFilmic").unwrap().as_ptr(),
                std::ffi::CString::new("Surface created").unwrap().as_ptr(),
            );
        }

        let (physical_device, _) = engine.pick_physical_device()?;

        let queue_family_index = 0;
        let queue_priorities = [1.0];
        let queue_create_info = vk::DeviceQueueCreateInfo::builder()
            .queue_family_index(queue_family_index)
            .queue_priorities(&queue_priorities);

        let device_extension_names = [
            ash::extensions::khr::Swapchain::name().as_ptr(),
            ash::vk::AndroidExternalMemoryAndroidHardwareBufferFn::name().as_ptr(),
            c"VK_EXT_queue_family_foreign".as_ptr(),
            c"VK_KHR_external_memory".as_ptr(),
            c"VK_KHR_sampler_ycbcr_conversion".as_ptr(),
        ];

        let mut features11 =
            vk::PhysicalDeviceVulkan11Features::builder().sampler_ycbcr_conversion(true);

        let device_create_info = vk::DeviceCreateInfo::builder()
            .queue_create_infos(std::slice::from_ref(&queue_create_info))
            .enabled_extension_names(&device_extension_names)
            .push_next(&mut features11);

        let device = unsafe {
            engine
                .instance
                .create_device(physical_device, &device_create_info, None)?
        };

        let pool_info = vk::CommandPoolCreateInfo::builder()
            .queue_family_index(queue_family_index)
            .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER);
        let command_pool = unsafe { device.create_command_pool(&pool_info, None)? };
        let queue = unsafe { device.get_device_queue(queue_family_index, 0) };

        let preview_pipeline = PreviewPipeline::new(
            &engine.entry,
            &engine.instance,
            &device,
            physical_device,
            surface,
            matrix,
        )
        .ok();

        let gpu_pipeline = crate::vulkan::gpu_pipeline::GpuPipeline::new(
            &engine.instance,
            physical_device,
            &device,
        )
        .ok();

        Ok(Self {
            engine,
            surface,
            device,
            lut_image: None,
            preview_pipeline,
            gpu_pipeline,
            command_pool,
            queue,
        })
    }

    /// Renders a preview frame.
    ///
    /// # Safety
    /// `ahb_ptr` must be a valid pointer to an AHardwareBuffer.
    pub unsafe fn render_preview_frame(
        &mut self,
        ahb_ptr: *mut ndk_sys::AHardwareBuffer,
        width: u32,
        height: u32,
    ) -> Result<(), String> {
        if let Some(pipeline) = &mut self.preview_pipeline {
            // SAFETY: The caller guarantees that `ahb_ptr` is valid.
            unsafe {
                pipeline.render(ahb_ptr, self.lut_image.as_ref(), width, height)?;
            }
        }
        Ok(())
    }

    pub fn process_offline_capture(
        &mut self,
        raw_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: crate::recipe::FilmRecipe,
    ) -> Option<Vec<u8>> {
        if let Some(pipeline) = &self.gpu_pipeline {
            let ctx = crate::vulkan::memory::UploadContext {
                instance: &self.engine.instance,
                p_device: self.engine.pick_physical_device().ok()?.0,
                device: &self.device,
                queue: self.queue,
                command_pool: self.command_pool,
            };
            if let Ok(rgb_bytes) = pipeline.process(
                &ctx,
                raw_bytes,
                width,
                height,
                &recipe,
                self.lut_image.as_ref(),
            ) {
                let buffer = crate::pipeline::RgbBuffer {
                    width,
                    height,
                    pixels: rgb_bytes,
                };
                return crate::pipeline::encode_jpeg(&buffer).ok();
            }
        }
        None
    }

    pub fn set_thermal_throttling(&mut self, _throttled: bool) {}

    pub fn load_lut(&mut self, data: Vec<u8>) {
        if let Ok(content) = std::str::from_utf8(&data) {
            if let Ok(preset) = crate::color_science::lut::FilmPreset::from_cube(content) {
                if let Ok((p_device, _)) = self.engine.pick_physical_device() {
                    let image_size = preset.size as u32;
                    let num_elements = (image_size * image_size * image_size * 4) as usize;
                    if preset.raw_floats.len() == num_elements {
                        if let Ok(gpu_image) = crate::vulkan::memory::GpuImage3D::new(
                            &self.engine.instance,
                            p_device,
                            &self.device,
                            image_size,
                        ) {
                            let data_bytes = num_elements as u64 * 4; // 4 bytes per f32
                            if let Err(e) =
                                gpu_image.write_data(&self.device, &preset.raw_floats, data_bytes)
                            {
                                println!("Failed to write lut data to GPU: {:?}", e);
                            }

                            if let Some(old) = self.lut_image.take() {
                                old.destroy(&self.device);
                            }
                            self.lut_image = Some(gpu_image);
                        }
                    }
                }
            }
        }
    }
}

#[cfg(target_os = "android")]
impl Drop for VulkanContext {
    fn drop(&mut self) {
        if let Some(pipeline) = self.gpu_pipeline.take() {
            pipeline.destroy();
        }
        self.preview_pipeline.take();

        // SAFETY: The handles are valid and owned by this context.
        unsafe {
            self.device.destroy_command_pool(self.command_pool, None);
            self.device.destroy_device(None);
            let surface_loader =
                ash::extensions::khr::Surface::new(&self.engine.entry, &self.engine.instance);
            surface_loader.destroy_surface(self.surface, None);
        }
    }
}
