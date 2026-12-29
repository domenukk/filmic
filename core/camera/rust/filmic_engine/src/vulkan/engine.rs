use ash::{Entry, Instance, vk};

const APP_NAME: &std::ffi::CStr = c"FilmicHeadless";
const ENGINE_NAME: &std::ffi::CStr = c"VulkanEngine";
/// Minimum Vulkan API version required across compute and preview paths (`1.1.0`).
pub const API_VERSION: u32 = vk::make_api_version(0, 1, 1, 0);

/// The core graphics context for the Filmic camera.
/// Capable of initializing identically on Android's Surface and Linux's headless compute modes.
pub struct VulkanEngine {
    pub instance: Instance,
    pub entry: Entry,
}

impl VulkanEngine {
    fn load_entry() -> Result<Entry, Box<dyn std::error::Error>> {
        static CACHED_ENTRY: std::sync::OnceLock<Entry> = std::sync::OnceLock::new();
        if let Some(entry) = CACHED_ENTRY.get() {
            return Ok(entry.clone());
        }
        // SAFETY: Loading a dynamic library is unsafe, but necessary for Vulkan initialization.
        let entry = unsafe { Entry::load() }?;
        if CACHED_ENTRY.set(entry.clone()).is_err() {
            log::debug!("Vulkan Entry cache was concurrently initialized");
        }
        Ok(entry)
    }

    fn create_instance(entry: &Entry) -> Result<Instance, Box<dyn std::error::Error>> {
        let app_info = vk::ApplicationInfo::default()
            .application_name(APP_NAME)
            .application_version(0)
            .engine_name(ENGINE_NAME)
            .engine_version(0)
            // Request Vulkan 1.1 for standard Compute features
            .api_version(API_VERSION);

        #[cfg(target_vendor = "apple")]
        let extension_names = vec![
            c"VK_KHR_portability_enumeration"
                .as_ptr()
                .cast::<std::ffi::c_char>(),
            c"VK_KHR_get_physical_device_properties2"
                .as_ptr()
                .cast::<std::ffi::c_char>(),
        ];
        #[cfg(target_os = "android")]
        let extension_names = vec![
            ash::khr::surface::NAME.as_ptr(),
            ash::khr::android_surface::NAME.as_ptr(),
        ];
        #[cfg(not(any(target_vendor = "apple", target_os = "android")))]
        let extension_names = vec![];

        #[cfg(target_vendor = "apple")]
        let flags = vk::InstanceCreateFlags::ENUMERATE_PORTABILITY_KHR;
        #[cfg(not(target_vendor = "apple"))]
        let flags = vk::InstanceCreateFlags::empty();

        let create_info = vk::InstanceCreateInfo::default()
            .application_info(&app_info)
            .enabled_extension_names(&extension_names)
            .flags(flags);

        // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
        unsafe {
            entry
                .create_instance(&create_info, None)
                .map_err(Into::into)
        }
    }

    /// Bootstraps our Vulkan API. Works the exact same natively on a Pixel Phone
    /// or on the Lavapipe software backend for continuous integration.
    ///
    /// # Errors
    ///
    /// Returns an error if the Vulkan entry point cannot be loaded or instance creation fails.
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let entry = Self::load_entry()?;
        let instance = Self::create_instance(&entry)?;
        Ok(Self { instance, entry })
    }

    fn enumerate_physical_devices(
        instance: &Instance,
    ) -> Result<Vec<vk::PhysicalDevice>, Box<dyn std::error::Error>> {
        // SAFETY: Vulkan instance is valid.
        unsafe { instance.enumerate_physical_devices().map_err(Into::into) }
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
    ///
    /// # Errors
    ///
    /// Returns an error if no Vulkan physical devices are available or device name parsing fails.
    pub fn pick_physical_device(
        &self,
    ) -> Result<(vk::PhysicalDevice, String), Box<dyn std::error::Error>> {
        let physical_devices = Self::enumerate_physical_devices(&self.instance)?;

        let mut fallback = None;

        for dev in physical_devices {
            let props = Self::get_physical_device_properties(&self.instance, dev);
            if props.api_version < API_VERSION {
                log::debug!(
                    "Skipping Vulkan physical device with unsupported API version {}.{}.{}",
                    vk::api_version_major(props.api_version),
                    vk::api_version_minor(props.api_version),
                    vk::api_version_patch(props.api_version),
                );
                continue;
            }
            let name_str = Self::parse_device_name(&props)?;

            if props.device_type == vk::PhysicalDeviceType::DISCRETE_GPU
                || props.device_type == vk::PhysicalDeviceType::INTEGRATED_GPU
            {
                return Ok((dev, name_str));
            }
            // If it's a CPU/Virtual GPU we keep it as fallback (e.g. Android Tensor / Lavapipe)
            fallback = Some((dev, name_str));
        }

        fallback.ok_or_else(|| "No Vulkan 1.1+ physical devices exist locally!".into())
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

/// Dynamically queries the physical device for a queue family supporting `COMPUTE | GRAPHICS`
/// (preferred for unified preview + compute) or falls back to any `COMPUTE`-capable queue family.
///
/// # Errors
///
/// Returns an error if no compute-capable queue family exists on `pdevice`.
pub fn find_compute_queue_family(
    instance: &Instance,
    pdevice: vk::PhysicalDevice,
) -> Result<u32, Box<dyn std::error::Error>> {
    // SAFETY: `pdevice` is a valid physical device enumerated from `instance`.
    let families = unsafe { instance.get_physical_device_queue_family_properties(pdevice) };
    let both = vk::QueueFlags::COMPUTE | vk::QueueFlags::GRAPHICS;
    if let Some(index) = families
        .iter()
        .position(|props| props.queue_flags.contains(both))
        .or_else(|| {
            families
                .iter()
                .position(|props| props.queue_flags.contains(vk::QueueFlags::COMPUTE))
        })
    {
        return Ok(u32::try_from(index)?);
    }
    Err("No Vulkan queue family with COMPUTE support found".into())
}
