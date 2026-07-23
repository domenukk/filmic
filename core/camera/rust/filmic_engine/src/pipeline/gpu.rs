use std::sync::{Mutex, OnceLock};

use ash::vk;

use super::{RgbBuffer, encode_jpeg};
use crate::recipe::FilmRecipe;

/// Cached Vulkan resources that persist across `gpu_processing()` calls.
///
/// Creating a Vulkan engine, picking a physical device, creating a logical device,
/// and compiling shaders can take hundreds of milliseconds. By caching these across
/// calls we only pay that cost once (on first invocation).
///
/// The `Drop` impl is intentionally absent — Vulkan resources are cleaned up on
/// process exit. This avoids double-free issues when the `OnceLock` is dropped at
/// program teardown while other threads might still reference the device.
struct CachedVulkanContext {
    engine: crate::vulkan::engine::VulkanEngine,
    device: ash::Device,
    physical_device: vk::PhysicalDevice,
    queue: vk::Queue,
    queue_family_index: u32,
}

/// Global cache for the Vulkan context. Initialised once on first use and never
/// destroyed (resources are reclaimed by the OS on process exit).
///
/// The inner `Result` captures initialisation failures so that subsequent calls
/// also see the error (rather than retrying and potentially leaking).
static VULKAN_CONTEXT: OnceLock<Result<Mutex<CachedVulkanContext>, String>> = OnceLock::new();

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

/// RAII guard that ensures the transient command pool is destroyed even on early return.
///
/// Unlike the previous `StandaloneGpuGuard`, this does NOT destroy the device —
/// the device is owned by the global `CachedVulkanContext`.
struct CommandPoolGuard {
    device: ash::Device,
    command_pool: vk::CommandPool,
}

impl Drop for CommandPoolGuard {
    fn drop(&mut self) {
        // SAFETY: The command pool is exclusively owned by this guard and is no longer in use.
        // The device is kept alive by the global CachedVulkanContext.
        unsafe {
            self.device.destroy_command_pool(self.command_pool, None);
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

/// Creates a fresh `CachedVulkanContext`, performing all expensive Vulkan init.
fn create_vulkan_context() -> Result<Mutex<CachedVulkanContext>, String> {
    let engine = crate::vulkan::engine::VulkanEngine::new()
        .map_err(|e| format!("VulkanEngine init failed: {e:?}"))?;

    let (pdevice, _device_name) = engine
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

    // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
    let device = unsafe {
        engine
            .instance
            .create_device(pdevice, &device_create_info, None)
            .map_err(|e| format!("Vulkan device creation failed: {e:?}"))?
    };

    // SAFETY: The queue family index was verified to support compute operations.
    let queue = unsafe { device.get_device_queue(queue_family_index, 0) };

    Ok(Mutex::new(CachedVulkanContext {
        engine,
        device,
        physical_device: pdevice,
        queue,
        queue_family_index,
    }))
}

/// Initialises the global `CachedVulkanContext` on first call, or returns
/// a reference to the existing one.
///
/// # Errors
///
/// Returns a `String` description if Vulkan initialization failed (on this or
/// any prior call).
fn get_or_init_vulkan_context() -> Result<&'static Mutex<CachedVulkanContext>, String> {
    let result = VULKAN_CONTEXT.get_or_init(create_vulkan_context);
    result.as_ref().map_err(String::clone)
}

/// Runs the full GPU-accelerated image processing pipeline on a single image.
///
/// Performs demosaicing (for raw Bayer input) or passthrough (for JPEG),
/// followed by colour grading via the film recipe, and encodes the result
/// as a JPEG at the requested `quality`.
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
    let ctx_mutex =
        get_or_init_vulkan_context().map_err(|e| format!("Vulkan context init failed: {e}"))?;
    let vk_ctx = ctx_mutex
        .lock()
        .map_err(|e| format!("Vulkan context lock poisoned: {e}"))?;

    let command_pool = create_vulkan_command_pool(&vk_ctx.device, vk_ctx.queue_family_index)
        .map_err(|e| format!("Command pool creation failed: {e:?}"))?;

    // RAII guard ensures command_pool is destroyed on any exit path.
    // The device itself is NOT destroyed — it lives in the global cache.
    let guard = CommandPoolGuard {
        device: vk_ctx.device.clone(),
        command_pool,
    };

    let pipeline = crate::vulkan::gpu_pipeline::GpuPipeline::new(
        &vk_ctx.engine.instance,
        vk_ctx.physical_device,
        &vk_ctx.device,
    )
    .map_err(|e| format!("GPU pipeline creation failed: {e:?}"))?;

    let ctx = crate::vulkan::memory::UploadContext {
        instance: &vk_ctx.engine.instance,
        p_device: vk_ctx.physical_device,
        device: &vk_ctx.device,
        queue: vk_ctx.queue,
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

    // GPU pipeline now outputs RGB directly (alpha already stripped during readback).
    let buffer = RgbBuffer {
        width: actual_width,
        height: actual_height,
        pixels: result,
    };

    let jpeg = encode_jpeg(&buffer, quality).map_err(|e| format!("JPEG encoding failed: {e}"))?;

    // guard dropped here: destroys command_pool (device stays alive in cache)
    drop(guard);

    Ok(jpeg)
}
