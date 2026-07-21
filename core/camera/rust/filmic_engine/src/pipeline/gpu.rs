use ash::vk;

use super::{RgbBuffer, encode_jpeg};
use crate::recipe::FilmRecipe;

/// Creates a Vulkan logical device from the given physical device.
///
/// # Errors
///
/// Returns an error if Vulkan device creation fails.
///
/// # Safety
///
/// The caller must ensure the instance, physical device, and create info are valid.
fn create_vulkan_device(
    instance: &ash::Instance,
    pdevice: vk::PhysicalDevice,
    create_info: &vk::DeviceCreateInfo,
) -> Result<ash::Device, Box<dyn std::error::Error>> {
    // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
    unsafe { Ok(instance.create_device(pdevice, create_info, None)?) }
}

/// Creates a transient Vulkan command pool for the given queue family.
///
/// # Errors
///
/// Returns an error if command pool creation fails.
fn create_vulkan_command_pool(
    device: &ash::Device,
    queue_family_index: u32,
) -> Result<vk::CommandPool, Box<dyn std::error::Error>> {
    let pool_info = vk::CommandPoolCreateInfo::builder()
        .queue_family_index(queue_family_index)
        .flags(vk::CommandPoolCreateFlags::TRANSIENT);

    // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
    unsafe { Ok(device.create_command_pool(&pool_info, None)?) }
}

/// RAII guard that ensures Vulkan resources are destroyed even on early return.
struct StandaloneGpuGuard {
    device: ash::Device,
    command_pool: vk::CommandPool,
}

impl Drop for StandaloneGpuGuard {
    fn drop(&mut self) {
        // SAFETY: The command pool and device are exclusively owned by this guard and are no longer in use.
        unsafe {
            self.device.destroy_command_pool(self.command_pool, None);
            self.device.destroy_device(None);
        }
    }
}

/// Finds a queue family index that supports compute operations.
///
/// # Errors
///
/// Returns an error if no compute-capable queue family is found.
fn find_compute_queue_family(
    instance: &ash::Instance,
    pdevice: vk::PhysicalDevice,
) -> Result<u32, String> {
    // SAFETY: `instance` and `pdevice` are valid Vulkan handles.
    let queue_families = unsafe { instance.get_physical_device_queue_family_properties(pdevice) };
    for (index, family) in queue_families.iter().enumerate() {
        if family.queue_flags.contains(vk::QueueFlags::COMPUTE) {
            #[allow(clippy::cast_possible_truncation)] // Queue family indices fit in u32
            return Ok(index as u32);
        }
    }
    Err("No compute-capable queue family found".to_string())
}

/// Runs the full GPU processing pipeline: demosaic → grade → JPEG encode.
///
/// # Errors
///
/// Returns a `String` description if Vulkan initialization, GPU processing,
/// or JPEG encoding fails.
// Vulkan device creation, pipeline setup, dispatch, and teardown are
// inherently sequential steps that don't benefit from splitting.
#[allow(clippy::too_many_lines)]
pub fn gpu_processing(
    file_bytes: &[u8],
    recipe: &FilmRecipe,
    width: u32,
    height: u32,
    quality: u8,
) -> Result<Vec<u8>, String> {
    let engine = crate::vulkan::engine::VulkanEngine::new()
        .map_err(|e| format!("VulkanEngine init failed: {e:?}"))?;

    let (pdevice, _) = engine
        .pick_physical_device()
        .map_err(|e| format!("No suitable GPU device: {e:?}"))?;

    let queue_family_index = find_compute_queue_family(&engine.instance, pdevice)?;
    let queue_priorities = [1.0];
    let queue_create_info = vk::DeviceQueueCreateInfo::builder()
        .queue_family_index(queue_family_index)
        .queue_priorities(&queue_priorities);

    // Request only the extensions the device actually supports.
    // SAFETY: The instance and physical device handles are valid; the call is idempotent.
    let available_extensions: Vec<vk::ExtensionProperties> = unsafe {
        engine
            .instance
            .enumerate_device_extension_properties(pdevice)
            .map_err(|e| format!("Failed to enumerate device extensions: {e:?}"))?
    };
    let has_ext = |name: &std::ffi::CStr| -> bool {
        available_extensions.iter().any(|e| {
            // SAFETY: extension_name is always null-terminated by Vulkan
            let e_name = unsafe { std::ffi::CStr::from_ptr(e.extension_name.as_ptr()) };
            e_name == name
        })
    };

    let mut device_extension_ptrs = Vec::new();
    if has_ext(ash::extensions::khr::Swapchain::name()) {
        device_extension_ptrs.push(ash::extensions::khr::Swapchain::name().as_ptr());
    }
    if has_ext(vk::AndroidExternalMemoryAndroidHardwareBufferFn::name()) {
        device_extension_ptrs
            .push(vk::AndroidExternalMemoryAndroidHardwareBufferFn::name().as_ptr());
    }

    let device_create_info = vk::DeviceCreateInfo::builder()
        .queue_create_infos(std::slice::from_ref(&queue_create_info))
        .enabled_extension_names(&device_extension_ptrs);

    let device = create_vulkan_device(&engine.instance, pdevice, &device_create_info)
        .map_err(|e| format!("Vulkan device creation failed: {e:?}"))?;

    // SAFETY: The queue family index was verified to support compute operations.
    let queue = unsafe { device.get_device_queue(queue_family_index, 0) };

    let command_pool = create_vulkan_command_pool(&device, queue_family_index).map_err(|e| {
        // SAFETY: Device is valid and was just created; no resources depend on it yet.
        unsafe {
            device.destroy_device(None);
        }
        format!("Command pool creation failed: {e:?}")
    })?;

    // RAII guard ensures command_pool + device are destroyed on any exit path
    let guard = StandaloneGpuGuard {
        device: device.clone(),
        command_pool,
    };

    let pipeline =
        crate::vulkan::gpu_pipeline::GpuPipeline::new(&engine.instance, pdevice, &device)
            .map_err(|e| format!("GPU pipeline creation failed: {e:?}"))?;

    let ctx = crate::vulkan::memory::UploadContext {
        instance: &engine.instance,
        p_device: pdevice,
        device: &device,
        queue,
        command_pool,
    };

    let mut actual_width = width;
    let mut actual_height = height;

    let result = if file_bytes.starts_with(&[0xFF, 0xD8]) {
        // Decode JPEG on CPU
        let img = image::load_from_memory(file_bytes)
            .map_err(|e| format!("Failed to decode input JPEG: {e}"))?;
        let rgb = img.to_rgb8();
        actual_width = rgb.width();
        actual_height = rgb.height();

        pipeline
            .process_rgb(&ctx, &rgb, rgb.width(), rgb.height(), recipe, None)
            .map_err(|e| {
                pipeline.destroy();
                format!("GPU RGB processing failed: {e:?}")
            })?
    } else {
        // RAW Bayer input
        let w_usize = width as usize;
        let h_usize = height as usize;
        let expected_8bit = w_usize.checked_mul(h_usize).ok_or("Buffer size overflow")?;
        let expected_16bit = expected_8bit.checked_mul(2).ok_or("Buffer size overflow")?;
        if file_bytes.len() != expected_8bit && file_bytes.len() != expected_16bit {
            pipeline.destroy();
            return Err(format!(
                "Mismatched Bayer buffer size: {} bytes (expected {} or {})",
                file_bytes.len(),
                expected_8bit,
                expected_16bit
            ));
        }

        pipeline
            .process(&ctx, file_bytes, width, height, recipe, None)
            .map_err(|e| {
                pipeline.destroy();
                format!("GPU RAW processing failed: {e:?}")
            })?
    };

    pipeline.destroy();

    // GPU pipeline outputs RGBA (4 bytes/pixel) — strip alpha for RGB JPEG encoding
    let pixel_count = (actual_width as usize)
        .checked_mul(actual_height as usize)
        .ok_or("Buffer size overflow")?;
    let capacity = pixel_count.checked_mul(3).ok_or("Buffer size overflow")?;
    let mut rgb_pixels = Vec::with_capacity(capacity);
    for rgba in result.chunks_exact(4) {
        rgb_pixels.extend_from_slice(&rgba[..3]);
    }
    drop(result); // Free RGBA buffer immediately

    let buffer = RgbBuffer {
        width: actual_width,
        height: actual_height,
        pixels: rgb_pixels,
    };

    let jpeg = encode_jpeg(&buffer, quality).map_err(|e| format!("JPEG encoding failed: {e}"))?;

    // guard dropped here: destroys command_pool and device
    drop(guard);

    Ok(jpeg)
}
