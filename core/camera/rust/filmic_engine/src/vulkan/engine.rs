use ash::{Entry, Instance, vk};

const APP_NAME: &std::ffi::CStr = c"FilmicHeadless";
const ENGINE_NAME: &std::ffi::CStr = c"VulkanEngine";
const API_VERSION: u32 = vk::make_api_version(0, 1, 1, 0);

/// The core graphics context for the Filmic camera.
/// Capable of initializing identically on Android's Surface and Linux's headless compute modes.
pub struct VulkanEngine {
    pub entry: Entry,
    pub instance: Instance,
}

impl VulkanEngine {
    fn load_entry() -> Result<Entry, Box<dyn std::error::Error>> {
        // SAFETY: Loading a dynamic library is unsafe, but necessary for Vulkan initialization.
        unsafe { Entry::load().map_err(|e| e.into()) }
    }

    fn create_instance(entry: &Entry) -> Result<Instance, Box<dyn std::error::Error>> {
        let app_info = vk::ApplicationInfo::builder()
            .application_name(APP_NAME)
            .application_version(0)
            .engine_name(ENGINE_NAME)
            .engine_version(0)
            // Request Vulkan 1.1 for standard Compute features
            .api_version(API_VERSION);

        #[cfg(any(target_vendor = "apple", target_os = "android"))]
        #[allow(unused_mut)]
        let mut extension_names = vec![];
        #[cfg(not(any(target_vendor = "apple", target_os = "android")))]
        let extension_names = vec![];
        #[cfg(target_vendor = "apple")]
        let mut flags = vk::InstanceCreateFlags::empty();
        #[cfg(not(target_vendor = "apple"))]
        let flags = vk::InstanceCreateFlags::empty();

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

        #[cfg(target_os = "android")]
        {
            extension_names.push(ash::extensions::khr::Surface::name().as_ptr());
            extension_names.push(ash::extensions::khr::AndroidSurface::name().as_ptr());
        }

        let create_info = vk::InstanceCreateInfo::builder()
            .application_info(&app_info)
            .enabled_extension_names(&extension_names)
            .flags(flags);

        // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
        unsafe {
            entry
                .create_instance(&create_info, None)
                .map_err(|e| e.into())
        }
    }

    /// Bootstraps our Vulkan API. Works the exact same natively on a Pixel Phone
    /// or on the Lavapipe software backend for continuous integration.
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let entry = Self::load_entry()?;
        let instance = Self::create_instance(&entry)?;
        Ok(Self { entry, instance })
    }

    fn enumerate_physical_devices(
        instance: &Instance,
    ) -> Result<Vec<vk::PhysicalDevice>, Box<dyn std::error::Error>> {
        // SAFETY: Vulkan instance is valid.
        unsafe { instance.enumerate_physical_devices().map_err(|e| e.into()) }
    }

    fn get_physical_device_properties(
        instance: &Instance,
        dev: vk::PhysicalDevice,
    ) -> vk::PhysicalDeviceProperties {
        // SAFETY: The physical device is valid as it came from enumerate_physical_devices.
        unsafe { instance.get_physical_device_properties(dev) }
    }

    fn parse_device_name(
        props: &vk::PhysicalDeviceProperties,
    ) -> Result<String, Box<dyn std::error::Error>> {
        // SAFETY: The string is guaranteed to be a null-terminated C string by the Vulkan API.
        let cstr = unsafe { std::ffi::CStr::from_ptr(props.device_name.as_ptr()) };
        Ok(cstr.to_str()?.to_string())
    }

    /// Selects the best physical computation device.
    /// In testing, this actively seeks out the Lavapipe CPU rasterizer.
    pub fn pick_physical_device(
        &self,
    ) -> Result<(vk::PhysicalDevice, String), Box<dyn std::error::Error>> {
        let physical_devices = Self::enumerate_physical_devices(&self.instance)?;

        let mut fallback = None;

        for dev in physical_devices {
            let props = Self::get_physical_device_properties(&self.instance, dev);
            let name_str = Self::parse_device_name(&props)?;

            if props.device_type == vk::PhysicalDeviceType::DISCRETE_GPU
                || props.device_type == vk::PhysicalDeviceType::INTEGRATED_GPU
            {
                return Ok((dev, name_str));
            }
            // If it's a CPU/Virtual GPU we keep it as fallback (e.g. Android Tensor / Lavapipe)
            fallback = Some((dev, name_str));
        }

        fallback.ok_or_else(|| "No Vulkan physical devices exist locally!".into())
    }
}

impl Drop for VulkanEngine {
    fn drop(&mut self) {
        // SAFETY: The Vulkan instance is valid and needs to be destroyed.
        unsafe {
            self.instance.destroy_instance(None);
        }
    }
}

impl std::fmt::Debug for VulkanEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VulkanEngine").finish()
    }
}
