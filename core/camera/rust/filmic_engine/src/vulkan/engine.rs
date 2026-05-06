use ash::{vk, Entry, Instance};

/// The core graphics context for the Filmic camera.
/// Capable of initializing identically on Android's Surface and Linux's headless compute modes.
pub struct VulkanEngine {
    pub entry: Entry,
    pub instance: Instance,
}

impl VulkanEngine {
    /// Bootstraps our Vulkan API. Works the exact same natively on a Pixel Phone
    /// or on the Lavapipe software backend for continuous integration.
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        // Dynamically load the Vulkan library (`libvulkan.so` on Linux/Android)
        let entry = unsafe { Entry::load()? };

        let app_info = vk::ApplicationInfo::builder()
            .application_name(c"FilmicHeadless")
            .application_version(0)
            .engine_name(c"VulkanEngine")
            .engine_version(0)
            // Request Vulkan 1.1 for standard Compute features
            .api_version(vk::make_api_version(0, 1, 1, 0));

        #[allow(unused_mut)]
        let mut extension_names = vec![];
        #[allow(unused_mut)]
        let mut flags = vk::InstanceCreateFlags::empty();

        #[cfg(target_vendor = "apple")]
        {
            extension_names.push(
                c"VK_KHR_portability_enumeration"
                    .as_ptr()
                    .cast::<std::ffi::c_char>(),
            );
            extension_names.push(
                c"VK_KHR_get_physical_device_properties2"
                    .as_ptr()
                    .cast::<std::ffi::c_char>(),
            );
            flags |= vk::InstanceCreateFlags::ENUMERATE_PORTABILITY_KHR;
        }

        let create_info = vk::InstanceCreateInfo::builder()
            .application_info(&app_info)
            .enabled_extension_names(&extension_names)
            .flags(flags);

        let instance = unsafe { entry.create_instance(&create_info, None)? };

        Ok(Self { entry, instance })
    }

    /// Selects the best physical computation device.
    /// In testing, this actively seeks out the Lavapipe CPU rasterizer.
    pub fn pick_physical_device(&self) -> Result<(vk::PhysicalDevice, String), &'static str> {
        let physical_devices = unsafe { self.instance.enumerate_physical_devices() }
            .map_err(|_| "Failed to enumerate physical devices")?;

        let mut fallback = None;

        for dev in physical_devices {
            let props = unsafe { self.instance.get_physical_device_properties(dev) };

            // Extract the CStr name safely
            let name_str = unsafe { std::ffi::CStr::from_ptr(props.device_name.as_ptr()) }
                .to_str()
                .unwrap_or("Unknown")
                .to_string();

            if props.device_type == vk::PhysicalDeviceType::CPU
                || props.device_type == vk::PhysicalDeviceType::OTHER
            {
                return Ok((dev, name_str));
            }
            // If it's a Discrete/Integrated GPU we keep it as fallback (e.g. Android Tensor)
            fallback = Some((dev, name_str));
        }

        fallback.ok_or("No Vulkan physical devices exist locally!")
    }
}

impl Drop for VulkanEngine {
    fn drop(&mut self) {
        unsafe {
            self.instance.destroy_instance(None);
        }
    }
}
