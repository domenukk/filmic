use filmic_engine::vulkan::{engine::VulkanEngine, pipeline::create_compute_shader};

#[test]
fn test_headless_vulkan_init() {
    // Attempt to bootstrap exactly the same way CameraX will inside Android
    let engine = VulkanEngine::new()
        .expect("Failed to create headless Vulkan Instance. Is Lavapipe missing?");

    // Pick the device (We want it to gracefully lock onto CPU / Lavapipe without hanging)
    let (_device, name) = engine
        .pick_physical_device()
        .expect("Failed to locate any valid Vulkan Rendering Device!");

    println!("Successfully Bootstrapped Headless Vulkan Context!");
    println!("Selected Render Device: {name:?}");

    // As long as this executes without panicking, the core `ash` boundary is completely safe!
}

#[test]

fn test_pass_through_compute_shader_compilation() {
    let engine = VulkanEngine::new().expect("Failed to create Vulkan Engine");
    let (physical_device, _) = engine
        .pick_physical_device()
        .expect("Failed to pick device");

    // Initialize a dummy ash::Device to test compilation
    let queue_family_index = 0;
    let queue_priorities = [1.0];
    let queue_create_info = ash::vk::DeviceQueueCreateInfo::default()
        .queue_family_index(queue_family_index)
        .queue_priorities(&queue_priorities);

    let device_create_info = ash::vk::DeviceCreateInfo::default()
        .queue_create_infos(std::slice::from_ref(&queue_create_info));

    let device = unsafe {
        engine
            .instance
            .create_device(physical_device, &device_create_info, None)
            .expect("Device creation failed")
    };

    // Test that WGSL from `passthrough.tmpl.wgsl` properly translates to Vulkan SPIR-V
    let shader = create_compute_shader(
        &device,
        filmic_engine::shaders::shader_bindings::passthrough::SOURCE,
    )
    .expect("Failed to create shader");
    drop(shader);

    // Also verify that `ycbcr_convert.tmpl.wgsl` combined-image-sampler SPIR-V loads cleanly
    let ycbcr_spv = include_bytes!(concat!(env!("OUT_DIR"), "/ycbcr_convert.spv"));
    let ycbcr_words: Vec<u32> = ycbcr_spv
        .as_chunks::<4>()
        .0
        .iter()
        .copied()
        .map(u32::from_le_bytes)
        .collect();
    let ycbcr_info = ash::vk::ShaderModuleCreateInfo::default().code(&ycbcr_words);
    let ycbcr_module = unsafe {
        device
            .create_shader_module(&ycbcr_info, None)
            .expect("Failed to create YCbCr VkShaderModule from ycbcr_convert.tmpl.wgsl")
    };
    unsafe {
        device.destroy_shader_module(ycbcr_module, None);
    }

    unsafe {
        device.destroy_device(None);
    }
}

#[test]

fn test_gpu_image_3d_allocation() {
    let engine = VulkanEngine::new().expect("Failed to create Vulkan Engine");
    let (physical_device, _) = engine
        .pick_physical_device()
        .expect("Failed to pick device");

    let queue_family_index = 0;
    let queue_priorities = [1.0];
    let queue_create_info = ash::vk::DeviceQueueCreateInfo::default()
        .queue_family_index(queue_family_index)
        .queue_priorities(&queue_priorities);

    let device_create_info = ash::vk::DeviceCreateInfo::default()
        .queue_create_infos(std::slice::from_ref(&queue_create_info));

    let device = unsafe {
        engine
            .instance
            .create_device(physical_device, &device_create_info, None)
            .expect("Device creation failed")
    };

    let size = 16;
    let result = filmic_engine::vulkan::memory::GpuImage3D::new(
        &engine.instance,
        physical_device,
        &device,
        size,
    );
    result.as_ref().expect("Failed to allocate 3D Image");
    let gpu_image = result.unwrap();

    let dummy_floats = vec![1.0; (size * size * size * 4) as usize];

    #[cfg(target_vendor = "apple")]
    let write_result = {
        let queue = unsafe { device.get_device_queue(queue_family_index, 0) };
        let pool_info = ash::vk::CommandPoolCreateInfo::default()
            .queue_family_index(queue_family_index)
            .flags(ash::vk::CommandPoolCreateFlags::TRANSIENT);
        let command_pool = unsafe { device.create_command_pool(&pool_info, None).unwrap() };

        let upload_ctx = filmic_engine::vulkan::memory::UploadContext {
            instance: &engine.instance,
            p_device: physical_device,
            device: &device,
            queue,
            command_pool,
        };
        let res = gpu_image.write_data_staged(&upload_ctx, &dummy_floats, size);

        unsafe {
            device.destroy_command_pool(command_pool, None);
        }
        res
    };

    #[cfg(not(target_vendor = "apple"))]
    let write_result = {
        let data_bytes = (dummy_floats.len() * 4) as u64;
        gpu_image.write_data(&device, &dummy_floats, data_bytes)
    };

    write_result
        .as_ref()
        .expect("Failed to write data to 3D Image");

    gpu_image.destroy(&device);

    unsafe {
        device.destroy_device(None);
    }
}
