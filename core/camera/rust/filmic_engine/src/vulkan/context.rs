//! Android Vulkan swapchain preview context wrapping [`VulkanEngine`], `VkSurfaceKHR`,
//! `VkDevice`, and [`PreviewPipeline`] with strict RAII teardown order.

use ash::vk;

#[cfg(target_os = "android")]
use crate::vulkan::engine::{API_VERSION as MIN_VULKAN_API_VERSION, VulkanEngine};
#[cfg(target_os = "android")]
use crate::vulkan::preview::{PreviewFrameTransform, PreviewPipeline};

/// RAII owner of a reference-counted Android `ANativeWindow` acquired from JNI.
#[cfg(target_os = "android")]
pub struct NativeWindowGuard(pub *mut ndk_sys::ANativeWindow);

// SAFETY: `ANativeWindow` is reference-counted (`ANativeWindow_acquire`/`ANativeWindow_release`)
// and only accessed while holding the serialized Vulkan preview context lock.
#[cfg(target_os = "android")]
unsafe impl Send for NativeWindowGuard {}

// SAFETY: Access to `NativeWindowGuard` is serialized by the caller's preview surface monitor lock.
#[cfg(target_os = "android")]
unsafe impl Sync for NativeWindowGuard {}

#[cfg(target_os = "android")]
impl Drop for NativeWindowGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: Pointer is non-null (checked above) and was acquired via JNI.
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
fn android_log(priority: ndk_sys::android_LogPriority, msg: &str) {
    crate::vulkan::android_log::write_android_log(priority, msg);
}

/// RAII cleanup guard ensuring any partial [`VulkanContext::new`] failure destroys child Vulkan
/// handles (`VkDevice` -> `VkSurfaceKHR` -> `VkInstance`) in strict reverse dependency order
/// (`VUID-vkDestroyInstance-instance-00629`).
#[cfg(target_os = "android")]
struct VulkanContextInitGuard {
    engine: Option<VulkanEngine>,
    surface: vk::SurfaceKHR,
    device: Option<ash::Device>,
    window_guard: Option<NativeWindowGuard>,
}

#[cfg(target_os = "android")]
impl VulkanContextInitGuard {
    const fn new(engine: VulkanEngine, window_guard: NativeWindowGuard) -> Self {
        Self {
            engine: Some(engine),
            surface: vk::SurfaceKHR::null(),
            device: None,
            window_guard: Some(window_guard),
        }
    }

    fn engine_ref(&self) -> Result<&VulkanEngine, Box<dyn std::error::Error>> {
        self.engine
            .as_ref()
            .ok_or_else(|| "VulkanContextInitGuard missing VulkanEngine".into())
    }

    fn into_context(
        mut self,
        preview_pipeline: Option<PreviewPipeline>,
    ) -> Result<VulkanContext, Box<dyn std::error::Error>> {
        let Some(engine) = self.engine.take() else {
            return Err("VulkanContextInitGuard missing VulkanEngine".into());
        };
        let Some(device) = self.device.take() else {
            return Err("VulkanContextInitGuard missing ash::Device".into());
        };
        let Some(window_guard) = self.window_guard.take() else {
            return Err("VulkanContextInitGuard missing NativeWindowGuard".into());
        };
        let surface = std::mem::replace(&mut self.surface, vk::SurfaceKHR::null());
        Ok(VulkanContext {
            engine,
            surface,
            window_guard,
            device,
            preview_pipeline,
        })
    }
}

#[cfg(target_os = "android")]
impl Drop for VulkanContextInitGuard {
    fn drop(&mut self) {
        if let Some(device) = self.device.take() {
            // SAFETY: Device was created during init and no PreviewPipeline holds child handles.
            unsafe {
                device.destroy_device(None);
            }
        }
        if self.surface != vk::SurfaceKHR::null()
            && let Some(engine) = &self.engine
        {
            let surface_loader = ash::khr::surface::Instance::new(&engine.entry, &engine.instance);
            // SAFETY: Surface belongs to `engine.instance` and is destroyed before `engine` drops.
            unsafe {
                surface_loader.destroy_surface(self.surface, None);
            }
            self.surface = vk::SurfaceKHR::null();
        }
        // Drop `engine` (`vkDestroyInstance`) strictly before releasing `ANativeWindow`.
        drop(self.engine.take());
        drop(self.window_guard.take());
    }
}

/// Android Vulkan preview surface context hosting the zero-copy `AHardwareBuffer` swapchain
/// [`PreviewPipeline`].
pub struct VulkanContext {
    engine: VulkanEngine,
    surface: vk::SurfaceKHR,
    window_guard: NativeWindowGuard,
    device: ash::Device,
    preview_pipeline: Option<PreviewPipeline>,
}

impl std::fmt::Debug for VulkanContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VulkanContext")
            .field("engine", &self.engine)
            .field("surface", &self.surface)
            .field("window_guard", &self.window_guard)
            .field("has_preview_pipeline", &self.preview_pipeline.is_some())
            .finish_non_exhaustive()
    }
}

#[cfg(target_os = "android")]
impl VulkanContext {
    /// Creates a new [`VulkanContext`] bound to an Android native window.
    ///
    /// # Errors
    ///
    /// Returns an error if Vulkan instance, surface, physical-device selection, or logical device
    /// creation fails.
    pub fn new(window_guard: NativeWindowGuard) -> Result<Self, Box<dyn std::error::Error>> {
        let window_ptr = window_guard.0;
        let engine = VulkanEngine::new()?;
        android_log(
            ndk_sys::android_LogPriority::ANDROID_LOG_INFO,
            "VulkanEngine created",
        );

        let mut init = VulkanContextInitGuard::new(engine, window_guard);
        init.surface = Self::create_android_surface(init.engine_ref()?, window_ptr)?;
        let (physical_device, _) = init.engine_ref()?.pick_physical_device()?;
        Self::validate_preview_physical_device(init.engine_ref()?, physical_device)?;
        let queue_family_index =
            find_compute_graphics_queue_family(init.engine_ref()?, physical_device, init.surface)?;
        let device =
            Self::create_logical_device(init.engine_ref()?, physical_device, queue_family_index)?;
        init.device = Some(device);

        let preview_pipeline = {
            let engine_ref = init.engine_ref()?;
            let device_ref = init
                .device
                .as_ref()
                .ok_or("VulkanContextInitGuard missing ash::Device")?;
            PreviewPipeline::new(
                &engine_ref.entry,
                &engine_ref.instance,
                device_ref,
                physical_device,
                init.surface,
                queue_family_index,
            )
            .map_or_else(
                |e| {
                    log::warn!(
                        "PreviewPipeline initialization failed (continuing without swapchain preview): {e}"
                    );
                    None
                },
                Some,
            )
        };
        crate::pipeline::grading::spawn_gpu_capture_pipelines_warmup_if_hardware();

        init.into_context(preview_pipeline)
    }

    fn create_android_surface(
        engine: &VulkanEngine,
        window_ptr: *mut ndk_sys::ANativeWindow,
    ) -> Result<vk::SurfaceKHR, Box<dyn std::error::Error>> {
        let android_surface_create_info =
            vk::AndroidSurfaceCreateInfoKHR::default().window(window_ptr.cast());
        let android_surface_loader =
            ash::khr::android_surface::Instance::new(&engine.entry, &engine.instance);
        // SAFETY: Instance and native window pointer are valid.
        let surface = unsafe {
            android_surface_loader.create_android_surface(&android_surface_create_info, None)?
        };
        android_log(
            ndk_sys::android_LogPriority::ANDROID_LOG_INFO,
            "Surface created",
        );
        Ok(surface)
    }

    unsafe fn destroy_vk_surface(&self, surface: vk::SurfaceKHR) {
        let surface_loader =
            ash::khr::surface::Instance::new(&self.engine.entry, &self.engine.instance);
        // SAFETY: Caller guarantees `surface` was created on `self.engine.instance`.
        unsafe { surface_loader.destroy_surface(surface, None) };
    }

    fn validate_preview_physical_device(
        engine: &VulkanEngine,
        physical_device: vk::PhysicalDevice,
    ) -> Result<(), Box<dyn std::error::Error>> {
        // SAFETY: `engine.instance` and `physical_device` are valid Vulkan handles.
        let props = unsafe {
            engine
                .instance
                .get_physical_device_properties(physical_device)
        };
        if props.api_version < MIN_VULKAN_API_VERSION {
            return Err(format!(
                "Vulkan physical device API version {}.{}.{} is below required 1.1.0",
                vk::api_version_major(props.api_version),
                vk::api_version_minor(props.api_version),
                vk::api_version_patch(props.api_version),
            )
            .into());
        }
        // SAFETY: `engine.instance` and `physical_device` are valid Vulkan handles.
        let ext_props = unsafe {
            engine
                .instance
                .enumerate_device_extension_properties(physical_device)?
        };
        for required in REQUIRED_PREVIEW_DEVICE_EXTENSIONS {
            let supported = ext_props.iter().any(|prop| {
                // SAFETY: `extension_name` is a NUL-terminated ASCII C string populated by Vulkan.
                let name = unsafe { std::ffi::CStr::from_ptr(prop.extension_name.as_ptr()) };
                name == required
            });
            if !supported {
                return Err(format!(
                    "Vulkan physical device lacks required preview extension {}",
                    required.to_string_lossy()
                )
                .into());
            }
        }
        let mut ycbcr_features = vk::PhysicalDeviceSamplerYcbcrConversionFeatures::default();
        let mut features2 = vk::PhysicalDeviceFeatures2::default().push_next(&mut ycbcr_features);
        // SAFETY: Physical device is verified Vulkan 1.1+ and `ycbcr_features` outlives the call.
        unsafe {
            engine
                .instance
                .get_physical_device_features2(physical_device, &mut features2);
        }
        if ycbcr_features.sampler_ycbcr_conversion != vk::TRUE {
            return Err(
                "Vulkan physical device does not support samplerYcbcrConversion feature".into(),
            );
        }
        Ok(())
    }

    fn create_logical_device(
        engine: &VulkanEngine,
        physical_device: vk::PhysicalDevice,
        queue_family_index: u32,
    ) -> Result<ash::Device, Box<dyn std::error::Error>> {
        let queue_priorities = [1.0];
        let queue_create_info = vk::DeviceQueueCreateInfo::default()
            .queue_family_index(queue_family_index)
            .queue_priorities(&queue_priorities);

        let device_extension_names = REQUIRED_PREVIEW_DEVICE_EXTENSIONS.map(std::ffi::CStr::as_ptr);

        let mut ycbcr_features = vk::PhysicalDeviceSamplerYcbcrConversionFeatures::default()
            .sampler_ycbcr_conversion(true);

        let device_create_info = vk::DeviceCreateInfo::default()
            .queue_create_infos(std::slice::from_ref(&queue_create_info))
            .enabled_extension_names(&device_extension_names)
            .push_next(&mut ycbcr_features);

        // SAFETY: Instance, physical device, and create info are valid.
        let device = unsafe {
            engine
                .instance
                .create_device(physical_device, &device_create_info, None)?
        };
        Ok(device)
    }

    /// Returns whether the Vulkan swapchain [`PreviewPipeline`] initialized successfully.
    #[must_use]
    pub const fn has_preview_pipeline(&self) -> bool {
        self.preview_pipeline.is_some()
    }

    /// Renders a preview frame with sensor rotation, selfie mirror, zoom crop, and optional
    /// thermal-throttle LOD (`thermal_throttled`) applied on GPU, resolving the active film-stock
    /// or custom 3D LUT.
    ///
    /// # Safety
    /// `ahb_ptr` must be a valid pointer to an `AHardwareBuffer`.
    ///
    /// # Errors
    /// Returns an error if the preview pipeline is unavailable or preview rendering fails.
    pub unsafe fn render_preview_frame_with_transform(
        &mut self,
        ahb_ptr: *mut ndk_sys::AHardwareBuffer,
        transform: PreviewFrameTransform,
        thermal_throttled: bool,
    ) -> Result<super::preview::PreviewRenderOutcome, String> {
        let Some(pipeline) = &mut self.preview_pipeline else {
            return Err("Vulkan PreviewPipeline unavailable".to_string());
        };
        // SAFETY: Caller guarantees `ahb_ptr` is valid for the duration of this call.
        unsafe { pipeline.render(ahb_ptr, None, thermal_throttled, transform) }
    }

    /// Detaches only the swapchain and `VkSurfaceKHR` before resizing an Android `Surface`,
    /// preserving `VkInstance`, `VkDevice`, compiled specialized pipelines, and the 3D LUT cache.
    ///
    /// Returns `true` when both the swapchain (if any) and `VkSurfaceKHR` were detached cleanly.
    /// If `suspend_swapchain()` fails (e.g. `VK_ERROR_DEVICE_LOST`), leaves `self.surface` intact
    /// so we never violate `VUID-vkDestroySurfaceKHR-surface-01266`.
    pub fn suspend_surface(&mut self) -> bool {
        if let Some(pipeline) = &mut self.preview_pipeline
            && !pipeline.suspend_swapchain()
        {
            return false;
        }
        if self.surface != vk::SurfaceKHR::null() {
            // SAFETY: Swapchain was suspended above while the device was idle.
            unsafe { self.destroy_vk_surface(self.surface) };
            self.surface = vk::SurfaceKHR::null();
        }
        true
    }

    /// Attaches a new/resized Android `ANativeWindow` surface to the existing `VulkanContext`,
    /// recreating only `VkSurfaceKHR`, `VkSwapchainKHR`, and swapchain-sized intermediate images.
    ///
    /// # Errors
    /// Returns an error if surface creation or swapchain recreation fails.
    pub fn rebind_surface(&mut self, new_window_guard: NativeWindowGuard) -> Result<(), String> {
        if !self.suspend_surface() {
            return Err("Failed suspending previous Vulkan swapchain before rebind".to_string());
        }
        let new_surface = Self::create_android_surface(&self.engine, new_window_guard.0)
            .map_err(|err| format!("Failed creating resized Android VkSurfaceKHR: {err}"))?;
        let Some(pipeline) = &mut self.preview_pipeline else {
            // SAFETY: `new_surface` was created above and never bound to a swapchain.
            unsafe { self.destroy_vk_surface(new_surface) };
            return Err("Vulkan PreviewPipeline unavailable during rebind".to_string());
        };
        if let Err(err) = pipeline.rebind_swapchain(&self.engine.entry, new_surface) {
            // SAFETY: `rebind_swapchain` failed before keeping any active swapchain on `new_surface`.
            unsafe { self.destroy_vk_surface(new_surface) };
            return Err(err);
        }
        self.surface = new_surface;
        self.window_guard = new_window_guard;
        Ok(())
    }

    /// Waits for all in-flight preview submissions to finish and releases cached `AHardwareBuffer`
    /// imports before a Camera2 `ImageReader` closes across a physical lens switch.
    pub fn flush_preview_inputs(&mut self) {
        if let Some(pipeline) = &mut self.preview_pipeline {
            pipeline.flush_imported_inputs();
        }
    }
}

#[cfg(target_os = "android")]
impl Drop for VulkanContext {
    fn drop(&mut self) {
        self.preview_pipeline.take();

        // SAFETY: All `PreviewPipeline` child resources have been destroyed above; destroy device
        // and surface strictly before `self.engine` (`vkDestroyInstance`) and `self.window_guard`.
        unsafe {
            self.device.destroy_device(None);
            if self.surface != vk::SurfaceKHR::null() {
                self.destroy_vk_surface(self.surface);
            }
        }
    }
}

#[cfg(target_os = "android")]
const REQUIRED_PREVIEW_DEVICE_EXTENSIONS: [&std::ffi::CStr; 6] = [
    ash::khr::swapchain::NAME,
    ash::android::external_memory_android_hardware_buffer::NAME,
    c"VK_EXT_queue_family_foreign",
    c"VK_KHR_external_memory",
    c"VK_KHR_dedicated_allocation",
    c"VK_KHR_sampler_ycbcr_conversion",
];

/// Finds a queue family index supporting `COMPUTE`, `GRAPHICS`, and presentation to `surface`.
///
/// # Errors
///
/// Returns an error if no suitable queue family is found on the physical device.
#[cfg(target_os = "android")]
fn find_compute_graphics_queue_family(
    engine: &VulkanEngine,
    pdevice: vk::PhysicalDevice,
    surface: vk::SurfaceKHR,
) -> Result<u32, Box<dyn std::error::Error>> {
    let required = vk::QueueFlags::COMPUTE | vk::QueueFlags::GRAPHICS;
    let surface_loader = ash::khr::surface::Instance::new(&engine.entry, &engine.instance);
    // SAFETY: The physical device handle is valid.
    let families = unsafe {
        engine
            .instance
            .get_physical_device_queue_family_properties(pdevice)
    };
    for (index, props) in families.iter().enumerate() {
        if !props.queue_flags.contains(required) {
            continue;
        }
        let family_index = u32::try_from(index)?;
        // SAFETY: `pdevice`, `family_index`, and `surface` belong to `engine.instance`.
        match unsafe {
            surface_loader.get_physical_device_surface_support(pdevice, family_index, surface)
        } {
            Ok(true) => return Ok(family_index),
            Ok(false) => {}
            Err(err) => {
                log::warn!(
                    "get_physical_device_surface_support failed for queue family {family_index}: {err:?}"
                );
            }
        }
    }
    Err("No queue family with COMPUTE + GRAPHICS + surface present support found".into())
}
