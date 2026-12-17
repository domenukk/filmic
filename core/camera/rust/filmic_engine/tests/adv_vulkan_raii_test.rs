use std::sync::Mutex;

use ash::vk;
use filmic_engine::vulkan::{
    common::VulkanCommon,
    engine::VulkanEngine,
    memory::{GpuBuffer, GpuImage3D},
    pipeline::FilmSimUniforms,
};

static VULKAN_TEST_LOCK: Mutex<()> = Mutex::new(());

const BUFFER_SIZE_BYTES: u64 = 256;
const IMAGE_3D_SIZE: u32 = 4;

/// Bootstraps a Vulkan test context, returning `None` when Vulkan is unavailable
/// (e.g. CI without GPU / Lavapipe).
fn setup_vulkan() -> Option<(VulkanEngine, ash::Device, vk::PhysicalDevice)> {
    let Ok(engine) = VulkanEngine::new() else {
        return None;
    };
    let Ok((p_device, _)) = engine.pick_physical_device() else {
        return None;
    };

    let Ok(queue_family_index) =
        filmic_engine::vulkan::engine::find_compute_queue_family(&engine.instance, p_device)
    else {
        return None;
    };

    let queue_info = vk::DeviceQueueCreateInfo::default()
        .queue_family_index(queue_family_index)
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
    let Ok(device) = (unsafe { engine.instance.create_device(p_device, &create_info, None) })
    else {
        return None;
    };
    Some((engine, device, p_device))
}

#[test]
fn vulkan_engine_drop_does_not_panic() {
    let test_lock = VULKAN_TEST_LOCK.lock().expect("vulkan test lock poisoned");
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
    drop(test_lock);
}

#[test]
fn gpu_buffer_create_and_destroy_no_crash() {
    let test_lock = VULKAN_TEST_LOCK.lock().expect("vulkan test lock poisoned");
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
    drop(test_lock);
}

#[test]
fn gpu_image_3d_create_and_destroy_no_crash() {
    let test_lock = VULKAN_TEST_LOCK.lock().expect("vulkan test lock poisoned");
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
    assert_eq!(
        image.layout,
        vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
        "GpuImage3D must be transitioned to SHADER_READ_ONLY_OPTIMAL on creation"
    );

    image.destroy(&device);

    // SAFETY: All child Vulkan images allocated from device have been destroyed.
    unsafe {
        device.destroy_device(None);
    }
    drop(test_lock);
}

#[test]
fn gpu_buffer_write_then_read_roundtrip() {
    let test_lock = VULKAN_TEST_LOCK.lock().expect("vulkan test lock poisoned");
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
    drop(test_lock);
}

#[test]
fn vulkan_common_persistent_film_sim_uniform_buffer_in_place_reuse() {
    let test_lock = VULKAN_TEST_LOCK.lock().expect("vulkan test lock poisoned");
    let Some((engine, device, p_device)) = setup_vulkan() else {
        eprintln!("SKIPPED: Vulkan not available");
        return;
    };

    let common = VulkanCommon::new(&engine.instance, p_device, &device)
        .expect("VulkanCommon creation should succeed");

    let slot_buffers = [
        common
            .allocate_film_sim_uniform_buffer(&engine.instance, p_device)
            .expect("slot 0 uniform buffer allocation should succeed"),
        common
            .allocate_film_sim_uniform_buffer(&engine.instance, p_device)
            .expect("slot 1 uniform buffer allocation should succeed"),
    ];
    let initial_handles = [
        (slot_buffers[0].buffer, slot_buffers[0].memory),
        (slot_buffers[1].buffer, slot_buffers[1].memory),
    ];

    for (frame_idx, (diag, saturation)) in
        [(1.0_f32, 0.85_f32), (1.1, 1.15), (1.2, 0.65), (1.3, 1.35)]
            .into_iter()
            .enumerate()
    {
        let slot = frame_idx % slot_buffers.len();
        let uniforms = FilmSimUniforms::from_matrix(
            [
                diag, 0.0, 0.0, 0.0, 0.0, diag, 0.0, 0.0, 0.0, 0.0, diag, 0.0, 0.0, 0.0, 0.0, 1.0,
            ],
            saturation,
        );
        common
            .update_film_sim_uniform_buffer(&slot_buffers[slot], &uniforms)
            .expect("in-place uniform buffer update should succeed");

        assert_eq!(
            (slot_buffers[slot].buffer, slot_buffers[slot].memory),
            initial_handles[slot],
            "persistent uniform buffer handle and device memory must not be reallocated per frame"
        );

        let readback: Vec<FilmSimUniforms> = slot_buffers[slot]
            .read_data(&device, 1)
            .expect("uniform buffer readback should succeed");
        assert_eq!(readback.len(), 1);
        assert_eq!(
            bytemuck::bytes_of(&readback[0]),
            bytemuck::bytes_of(&uniforms),
            "in-place updated FilmSimUniforms payload must match"
        );
    }

    for buf in &slot_buffers {
        buf.destroy(&device);
    }
    common.destroy();

    // SAFETY: All child Vulkan resources allocated from device have been destroyed.
    unsafe {
        device.destroy_device(None);
    }
    drop(test_lock);
}
