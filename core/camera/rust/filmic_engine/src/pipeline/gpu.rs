#![cfg(any(target_os = "android", target_os = "macos"))]

use ash::vk;

use super::{RgbBuffer, encode_jpeg};
use crate::recipe::FilmRecipe;

fn create_vulkan_device(
    instance: &ash::Instance,
    pdevice: vk::PhysicalDevice,
    create_info: &vk::DeviceCreateInfo,
) -> Result<ash::Device, Box<dyn std::error::Error>> {
    // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
    unsafe { Ok(instance.create_device(pdevice, create_info, None)?) }
}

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

pub fn try_gpu_processing(
    file_bytes: &[u8],
    recipe: &FilmRecipe,
    width: u32,
    height: u32,
) -> Option<Vec<u8>> {
    let engine = match crate::vulkan::engine::VulkanEngine::new() {
        Ok(e) => e,
        Err(e) => {
            println!("VulkanEngine::new failed: {:?}", e);
            return None;
        }
    };

    let (pdevice, _) = match engine.pick_physical_device() {
        Ok(p) => p,
        Err(e) => {
            println!("pick_physical_device failed: {:?}", e);
            return None;
        }
    };

    let queue_family_index = 0;
    let queue_priorities = [1.0];
    let queue_create_info = vk::DeviceQueueCreateInfo::builder()
        .queue_family_index(queue_family_index)
        .queue_priorities(&queue_priorities);

    // For standalone RAW→JPEG processing we only need compute.
    // Request AHB/Swapchain only if the device supports them.
    let available_extensions: Vec<vk::ExtensionProperties> = unsafe {
        engine
            .instance
            .enumerate_device_extension_properties(pdevice)
            .unwrap_or_default()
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

    let device = match create_vulkan_device(&engine.instance, pdevice, &device_create_info) {
        Ok(d) => d,
        Err(e) => {
            println!("create_vulkan_device failed: {:?}", e);
            return None;
        }
    };

    let queue = unsafe { device.get_device_queue(queue_family_index, 0) };

    let command_pool = match create_vulkan_command_pool(&device, queue_family_index) {
        Ok(cp) => cp,
        Err(e) => {
            println!("create_vulkan_command_pool failed: {:?}", e);
            return None;
        }
    };

    let pipeline =
        match crate::vulkan::gpu_pipeline::GpuPipeline::new(&engine.instance, pdevice, &device) {
            Ok(p) => p,
            Err(e) => {
                println!("GpuPipeline::new failed: {:?}", e);
                unsafe {
                    device.destroy_command_pool(command_pool, None);
                }
                return None;
            }
        };

    let ctx = crate::vulkan::memory::UploadContext {
        instance: &engine.instance,
        p_device: pdevice,
        device: &device,
        queue,
        command_pool,
    };

    let result = match pipeline.process(&ctx, file_bytes, width, height, recipe, None) {
        Ok(r) => r,
        Err(e) => {
            println!("pipeline.process failed: {:?}", e);
            unsafe {
                device.destroy_command_pool(command_pool, None);
            }
            return None;
        }
    };

    // GPU pipeline outputs RGBA (4 bytes/pixel) — strip alpha for RGB JPEG encoding
    let rgb_pixels: Vec<u8> = result
        .chunks_exact(4)
        .flat_map(|rgba| [rgba[0], rgba[1], rgba[2]])
        .collect();

    let buffer = RgbBuffer {
        width,
        height,
        pixels: rgb_pixels,
    };

    let jpeg = match encode_jpeg(&buffer, 95) {
        Ok(j) => j,
        Err(e) => {
            println!("encode_jpeg failed: {:?}", e);
            unsafe {
                device.destroy_command_pool(command_pool, None);
            }
            return None;
        }
    };

    unsafe {
        device.destroy_command_pool(command_pool, None);
    }
    Some(jpeg)
}
