use ash::vk;
use filmic_engine::vulkan::{engine::VulkanEngine, memory::GpuBuffer};

// Helper to quickly bootstrap a test context
fn setup_vulkan() -> (VulkanEngine, ash::Device, vk::PhysicalDevice) {
    let engine = VulkanEngine::new().expect("Failed to create Vulkan Engine");
    let (p_device, _) = engine
        .pick_physical_device()
        .expect("Failed to locate GPU/CPU device");

    let queue_info = vk::DeviceQueueCreateInfo::builder()
        .queue_family_index(0)
        .queue_priorities(&[1.0])
        .build();

    #[allow(unused_mut)]
    let mut extension_names = vec![];
    // MoltenVK on Apple platforms is a non-conformant Vulkan implementation.
    // We must enable the portability subset extension for device creation to satisfy the loader.
    #[cfg(target_vendor = "apple")]
    {
        extension_names.push(b"VK_KHR_portability_subset\0".as_ptr() as *const std::ffi::c_char);
    }

    let create_info = vk::DeviceCreateInfo::builder()
        .queue_create_infos(std::slice::from_ref(&queue_info))
        .enabled_extension_names(&extension_names);

    let device = unsafe { engine.instance.create_device(p_device, &create_info, None) }
        .expect("Failed to create logical device");

    (engine, device, p_device)
}

#[test]
fn test_vulkan_buffer_allocation_and_mapping() {
    let (engine, device, p_device) = setup_vulkan();
    let test_data: Vec<f32> = vec![0.5, 1.0, 1.5, 2.0, 2.5, 3.0];
    let size_in_bytes = (test_data.len() * std::mem::size_of::<f32>()) as u64;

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
    let (engine, device, p_device) = setup_vulkan();

    // Allocate exactly enough space for 2 floats
    let size_in_bytes = (2 * std::mem::size_of::<f32>()) as u64;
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

    assert!(
        result.is_err(),
        "Vulkan engine MUST block out of bounds writes!"
    );
    assert_eq!(
        result.unwrap_err(),
        "Input data exceeds capacity of GPU buffer!"
    );

    gpu_buffer.destroy(&device);
    unsafe {
        device.destroy_device(None);
    }
}

#[test]

fn test_memory_out_of_bounds_read_protection() {
    let (engine, device, p_device) = setup_vulkan();

    let size_in_bytes = (2 * std::mem::size_of::<f32>()) as u64;
    let gpu_buffer = GpuBuffer::new(
        &engine.instance,
        p_device,
        &device,
        size_in_bytes,
        vk::BufferUsageFlags::STORAGE_BUFFER,
    )
    .unwrap();

    // Try to read 3 floats - MUST FAIL gracefully
    let result: Result<Vec<f32>, &str> = gpu_buffer.read_data(&device, 3);

    assert!(result.is_err());
    assert_eq!(
        result.unwrap_err(),
        "Read request exceeds GPU buffer capacity."
    );

    gpu_buffer.destroy(&device);
    unsafe {
        device.destroy_device(None);
    }
}

#[test]

fn test_concurrent_buffer_lifecycles() {
    let (engine, device, p_device) = setup_vulkan();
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

fn test_extreme_floating_point_preservation() {
    let (engine, device, p_device) = setup_vulkan();

    let extreme_data: Vec<f32> = vec![
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        f32::MIN_POSITIVE,
        0.0,
        -0.0,
    ];
    let size_in_bytes = (extreme_data.len() * std::mem::size_of::<f32>()) as u64;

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

    assert_eq!(extreme_data[0].is_infinite(), downloaded[0].is_infinite());
    assert_eq!(extreme_data[1].is_infinite(), downloaded[1].is_infinite());
    assert_eq!(extreme_data[2], downloaded[2]);
    assert_eq!(extreme_data[3], downloaded[3]);

    gpu_buffer.destroy(&device);
    unsafe {
        device.destroy_device(None);
    }
}
