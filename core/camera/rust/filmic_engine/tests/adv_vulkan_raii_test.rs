use ash::vk;
use filmic_engine::vulkan::{
    engine::VulkanEngine,
    memory::{GpuBuffer, GpuImage3D},
};

const BUFFER_SIZE_BYTES: u64 = 256;
const IMAGE_3D_SIZE: u32 = 4;

/// Bootstraps a Vulkan test context, returning `None` when Vulkan is unavailable
/// (e.g. CI without GPU / Lavapipe).
fn setup_vulkan() -> Option<(VulkanEngine, ash::Device, vk::PhysicalDevice)> {
    let engine = VulkanEngine::new().ok()?;
    let (p_device, _) = engine.pick_physical_device().ok()?;

    let queue_info = vk::DeviceQueueCreateInfo::default()
        .queue_family_index(0)
        .queue_priorities(&[1.0]);

    let extension_names: Vec<*const std::ffi::c_char> = {
        #[cfg(target_vendor = "apple")]
        {
            vec![
                c"VK_KHR_portability_subset"
                    .as_ptr()
                    .cast::<std::ffi::c_char>(),
            ]
        }
        #[cfg(not(target_vendor = "apple"))]
        {
            vec![]
        }
    };

    let create_info = vk::DeviceCreateInfo::default()
        .queue_create_infos(std::slice::from_ref(&queue_info))
        .enabled_extension_names(&extension_names);

    // SAFETY: p_device and create_info are valid handles and pointers for the duration of create_device.
    let device = unsafe { engine.instance.create_device(p_device, &create_info, None) }.ok()?;
    Some((engine, device, p_device))
}

#[test]
fn vulkan_engine_drop_does_not_panic() {
    // Verifies that VulkanEngine's Drop impl (which calls destroy_instance)
    // executes cleanly without double-free or segfault.
    let Ok(engine) = VulkanEngine::new() else {
        // NOTE: silently skips without GPU
        eprintln!("SKIPPED: Vulkan not available");
        return;
    };

    let (_, device_name) = engine
        .pick_physical_device()
        .expect("should find at least one physical device");
    assert!(!device_name.is_empty(), "device name should be non-empty");

    // engine is dropped here — the test passes if no panic occurs
    drop(engine);
}

#[test]
fn gpu_buffer_create_and_destroy_no_crash() {
    let Some((engine, device, p_device)) = setup_vulkan() else {
        // NOTE: silently skips without GPU
        eprintln!("SKIPPED: Vulkan not available");
        return;
    };

    let gpu_buffer = GpuBuffer::new(
        &engine.instance,
        p_device,
        &device,
        BUFFER_SIZE_BYTES,
        vk::BufferUsageFlags::STORAGE_BUFFER,
    )
    .expect("GpuBuffer allocation should succeed");

    assert_eq!(gpu_buffer.size, BUFFER_SIZE_BYTES);

    gpu_buffer.destroy(&device);

    // SAFETY: All child Vulkan buffers allocated from device have been destroyed.
    unsafe {
        device.destroy_device(None);
    }
}

#[test]
fn gpu_image_3d_create_and_destroy_no_crash() {
    let Some((engine, device, p_device)) = setup_vulkan() else {
        // NOTE: silently skips without GPU
        eprintln!("SKIPPED: Vulkan not available");
        return;
    };

    let image = GpuImage3D::new(&engine.instance, p_device, &device, IMAGE_3D_SIZE)
        .expect("GpuImage3D allocation should succeed");

    // Verify the image handle is valid (non-null Vulkan handle)
    assert_ne!(
        image.image,
        vk::Image::null(),
        "allocated image handle must not be null"
    );
    assert_ne!(
        image.view,
        vk::ImageView::null(),
        "allocated image view must not be null"
    );

    image.destroy(&device);

    // SAFETY: All child Vulkan images allocated from device have been destroyed.
    unsafe {
        device.destroy_device(None);
    }
}

#[test]
fn gpu_buffer_write_then_read_roundtrip() {
    let Some((engine, device, p_device)) = setup_vulkan() else {
        // NOTE: silently skips without GPU
        eprintln!("SKIPPED: Vulkan not available");
        return;
    };

    let test_data: [f32; 4] = [1.0, 2.5, -3.0, 0.0];
    let size_bytes = (test_data.len() * size_of::<f32>()) as u64;

    let gpu_buffer = GpuBuffer::new(
        &engine.instance,
        p_device,
        &device,
        size_bytes,
        vk::BufferUsageFlags::STORAGE_BUFFER,
    )
    .expect("GpuBuffer allocation");

    gpu_buffer
        .write_data(&device, &test_data)
        .expect("write_data");
    let readback: Vec<f32> = gpu_buffer
        .read_data(&device, test_data.len())
        .expect("read_data");

    assert_eq!(
        readback.as_slice(),
        &test_data,
        "GPU roundtrip data mismatch"
    );

    gpu_buffer.destroy(&device);

    // SAFETY: All child Vulkan buffers allocated from device have been destroyed.
    unsafe {
        device.destroy_device(None);
    }
}
