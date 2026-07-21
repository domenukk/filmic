use ash::vk;
use filmic_engine::vulkan::{engine::VulkanEngine, memory::GpuBuffer};

// Helper to quickly bootstrap a test context
fn setup_vulkan() -> Option<(VulkanEngine, ash::Device, vk::PhysicalDevice)> {
    let engine = VulkanEngine::new().ok()?;
    let (p_device, _) = engine.pick_physical_device().ok()?;

    let queue_info = vk::DeviceQueueCreateInfo::builder()
        .queue_family_index(0)
        .queue_priorities(&[1.0])
        .build();

    let extension_names: Vec<*const std::ffi::c_char> = {
        #[cfg(target_vendor = "apple")]
        {
            vec![c"VK_KHR_portability_subset".as_ptr() as *const std::ffi::c_char]
        }
        #[cfg(not(target_vendor = "apple"))]
        {
            vec![]
        }
    };

    let create_info = vk::DeviceCreateInfo::builder()
        .queue_create_infos(std::slice::from_ref(&queue_info))
        .enabled_extension_names(&extension_names);

    let device = unsafe { engine.instance.create_device(p_device, &create_info, None) }.ok()?;

    Some((engine, device, p_device))
}

#[test]
fn test_vulkan_buffer_allocation_and_mapping() {
    let Some((engine, device, p_device)) = setup_vulkan() else {
        // NOTE: silently skips without GPU
        eprintln!("SKIPPED: Vulkan not available");
        return;
    };
    let test_data: Vec<f32> = vec![0.5, 1.0, 1.5, 2.0, 2.5, 3.0];
    let size_in_bytes = (test_data.len() * size_of::<f32>()) as u64;

    let gpu_buffer = GpuBuffer::new(
        &engine.instance,
        p_device,
        &device,
        size_in_bytes,
        vk::BufferUsageFlags::STORAGE_BUFFER,
    )
    .expect("Vulkan failed to allocate VRAM buffer!");

    gpu_buffer.write_data(&device, &test_data).unwrap();
    let downloaded_data: Vec<f32> = gpu_buffer.read_data(&device, test_data.len()).unwrap();

    assert_eq!(test_data, downloaded_data);
    gpu_buffer.destroy(&device);
    unsafe {
        device.destroy_device(None);
    }
}

#[test]

fn test_memory_out_of_bounds_write_protection() {
    let Some((engine, device, p_device)) = setup_vulkan() else {
        // NOTE: silently skips without GPU
        eprintln!("SKIPPED: Vulkan not available");
        return;
    };

    // Allocate exactly enough space for 2 floats
    let size_in_bytes = (2 * size_of::<f32>()) as u64;
    let gpu_buffer = GpuBuffer::new(
        &engine.instance,
        p_device,
        &device,
        size_in_bytes,
        vk::BufferUsageFlags::STORAGE_BUFFER,
    )
    .unwrap();

    // Try to write 3 floats - MUST FAIL gracefully, not segfault
    let overflow_data: Vec<f32> = vec![1.0, 2.0, 3.0];
    let result = gpu_buffer.write_data(&device, &overflow_data);

    {
        let err = result
            .as_ref()
            .expect_err("Vulkan engine MUST block out of bounds writes!");
        log::debug!(
            "Expected error {}: {:?}",
            "Vulkan engine MUST block out of bounds writes!",
            err
        );
    }
    assert_eq!(
        result.unwrap_err().to_string(),
        "Input data exceeds capacity of GPU buffer!"
    );

    gpu_buffer.destroy(&device);
    unsafe {
        device.destroy_device(None);
    }
}

#[test]

fn test_memory_out_of_bounds_read_protection() {
    let Some((engine, device, p_device)) = setup_vulkan() else {
        // NOTE: silently skips without GPU
        eprintln!("SKIPPED: Vulkan not available");
        return;
    };

    let size_in_bytes = (2 * size_of::<f32>()) as u64;
    let gpu_buffer = GpuBuffer::new(
        &engine.instance,
        p_device,
        &device,
        size_in_bytes,
        vk::BufferUsageFlags::STORAGE_BUFFER,
    )
    .unwrap();

    // Try to read 3 floats - MUST FAIL gracefully
    let result = gpu_buffer.read_data::<f32>(&device, 3);

    {
        let err = result.as_ref().unwrap_err();
        log::debug!("Expected error: {err:?}");
    }
    assert_eq!(
        result.unwrap_err().to_string(),
        "Read request exceeds GPU buffer capacity."
    );

    gpu_buffer.destroy(&device);
    unsafe {
        device.destroy_device(None);
    }
}

#[test]
// Exact bit-pattern comparison is intentional.
#[allow(clippy::cast_precision_loss, clippy::float_cmp)]
fn test_concurrent_buffer_lifecycles() {
    let Some((engine, device, p_device)) = setup_vulkan() else {
        // NOTE: silently skips without GPU
        eprintln!("SKIPPED: Vulkan not available");
        return;
    };
    let size_in_bytes = 1024; // 1 KB

    // Allocate 10 separate VRAM buffers
    let mut buffers = Vec::new();
    for _ in 0..10 {
        buffers.push(
            GpuBuffer::new(
                &engine.instance,
                p_device,
                &device,
                size_in_bytes,
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )
            .unwrap(),
        );
    }

    // Write distinct data to each buffer without crosstalk
    for (i, buffer) in buffers.iter().enumerate() {
        let pattern = vec![i as f32; 10]; // Fill with buffer index
        buffer.write_data(&device, &pattern).unwrap();
    }

    // Verify each buffer retained its isolated chunk
    for (i, buffer) in buffers.iter().enumerate() {
        let downloaded: Vec<f32> = buffer.read_data(&device, 10).unwrap();
        assert_eq!(downloaded[0], i as f32);
        assert_eq!(downloaded[9], i as f32);
        buffer.destroy(&device);
    }

    unsafe {
        device.destroy_device(None);
    }
}

#[test]
// Exact bit-pattern comparison is intentional.
#[allow(clippy::float_cmp)]
fn test_extreme_floating_point_preservation() {
    let Some((engine, device, p_device)) = setup_vulkan() else {
        // NOTE: silently skips without GPU
        eprintln!("SKIPPED: Vulkan not available");
        return;
    };

    let extreme_data: Vec<f32> = vec![
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        f32::MIN_POSITIVE,
        0.0,
        -0.0,
    ];
    let size_in_bytes = (extreme_data.len() * size_of::<f32>()) as u64;

    let gpu_buffer = GpuBuffer::new(
        &engine.instance,
        p_device,
        &device,
        size_in_bytes,
        vk::BufferUsageFlags::STORAGE_BUFFER,
    )
    .unwrap();
    gpu_buffer.write_data(&device, &extreme_data).unwrap();

    let downloaded: Vec<f32> = gpu_buffer.read_data(&device, extreme_data.len()).unwrap();

    // Verify +infinity preserved with correct sign
    assert!(
        downloaded[0].is_infinite() && downloaded[0].is_sign_positive(),
        "index 0 must be +infinity, got {}",
        downloaded[0]
    );
    // Verify -infinity preserved with correct sign
    assert!(
        downloaded[1].is_infinite() && downloaded[1].is_sign_negative(),
        "index 1 must be -infinity, got {}",
        downloaded[1]
    );
    // f32::MAX and MIN_POSITIVE exact match
    assert_eq!(extreme_data[2], downloaded[2], "f32::MAX must roundtrip");
    assert_eq!(
        extreme_data[3], downloaded[3],
        "f32::MIN_POSITIVE must roundtrip"
    );
    // Zero values
    assert_eq!(downloaded[4], 0.0, "0.0 must roundtrip");
    assert_eq!(downloaded[5], 0.0, "-0.0 must roundtrip as 0.0");

    gpu_buffer.destroy(&device);
    unsafe {
        device.destroy_device(None);
    }
}

#[test]
fn test_nan_gpu_roundtrip() {
    let Some((engine, device, p_device)) = setup_vulkan() else {
        // NOTE: silently skips without GPU
        eprintln!("SKIPPED: Vulkan not available");
        return;
    };

    let nan_data: Vec<f32> = vec![f32::NAN];
    let size_in_bytes = size_of::<f32>() as u64;

    let gpu_buffer = GpuBuffer::new(
        &engine.instance,
        p_device,
        &device,
        size_in_bytes,
        vk::BufferUsageFlags::STORAGE_BUFFER,
    )
    .expect("NaN buffer allocation");
    gpu_buffer
        .write_data(&device, &nan_data)
        .expect("write NaN");

    let downloaded: Vec<f32> = gpu_buffer.read_data(&device, 1).expect("read NaN");
    assert!(
        downloaded[0].is_nan(),
        "NaN must survive GPU roundtrip, got {}",
        downloaded[0]
    );

    gpu_buffer.destroy(&device);
    unsafe {
        device.destroy_device(None);
    }
}
