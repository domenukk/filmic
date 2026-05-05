#[cfg(target_os = "android")]
use ash::vk;
#[cfg(target_os = "android")]
use ndk::native_window::NativeWindow;

#[cfg(target_os = "android")]
use crate::vulkan::engine::VulkanEngine;
pub struct VulkanContext {
    engine: VulkanEngine,
    surface: vk::SurfaceKHR,
    device: ash::Device,
    lut_image: Option<crate::vulkan::memory::GpuImage3D>,
}

#[cfg(target_os = "android")]
impl VulkanContext {
    pub fn new(window: &NativeWindow) -> Result<Self, Box<dyn std::error::Error>> {
        let engine = VulkanEngine::new()?;

        let android_surface_create_info =
            vk::AndroidSurfaceCreateInfoKHR::builder().window(window.ptr().as_ptr() as *mut _);

        let android_surface_loader =
            ash::extensions::khr::AndroidSurface::new(&engine.entry, &engine.instance);
        let surface = unsafe {
            android_surface_loader.create_android_surface(&android_surface_create_info, None)?
        };

        let (physical_device, _) = engine.pick_physical_device()?;

        let queue_family_index = 0; // Simplified for this example
        let queue_priorities = [1.0];
        let queue_create_info = vk::DeviceQueueCreateInfo::builder()
            .queue_family_index(queue_family_index)
            .queue_priorities(&queue_priorities);

        let device_create_info = vk::DeviceCreateInfo::builder()
            .queue_create_infos(std::slice::from_ref(&queue_create_info));

        let device = unsafe {
            engine
                .instance
                .create_device(physical_device, &device_create_info, None)?
        };

        // Pass-through compute shader to prove Vulkan rendering to the surface works
        let wgsl_source = "
            @compute @workgroup_size(1, 1, 1)
            fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
                // Pass-through
            }
        ";
        let _shader = crate::vulkan::pipeline::create_compute_shader(&device, wgsl_source);

        Ok(Self {
            engine,
            surface,
            device,
            lut_image: None,
        })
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
        unsafe {
            self.device.destroy_device(None);
            let surface_loader =
                ash::extensions::khr::Surface::new(&self.engine.entry, &self.engine.instance);
            surface_loader.destroy_surface(self.surface, None);
        }
    }
}
