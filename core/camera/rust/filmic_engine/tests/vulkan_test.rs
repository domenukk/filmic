use filmic_engine::{
    constants::{RGBA_CHANNELS, SPIRV_WORD_BYTES},
    vulkan::{
        engine::VulkanEngine,
        memory::{GpuImage3D, UploadContext},
        pipeline::create_compute_shader,
    },
};

const DEFAULT_QUEUE_PRIORITY: f32 = 1.0;
const LUT_TEST_SIZE: u32 = 16;
const UNIT_FLOAT: f32 = 1.0;

#[test]
fn test_headless_vulkan_init() {
    let engine = VulkanEngine::new()
        .expect("Failed to create headless Vulkan Instance. Is Lavapipe missing?");

    let (_device, name) = engine
        .pick_physical_device()
        .expect("Failed to locate any valid Vulkan Rendering Device!");

    println!("Successfully Bootstrapped Headless Vulkan Context!");
    println!("Selected Render Device: {name:?}");
}

#[test]
fn test_pass_through_compute_shader_compilation() {
    let engine = VulkanEngine::new().expect("Failed to create Vulkan Engine");
    let (physical_device, _) = engine
        .pick_physical_device()
        .expect("Failed to pick device");

    let queue_family_index = 0;
    let queue_priorities = [DEFAULT_QUEUE_PRIORITY];
    let queue_create_info = ash::vk::DeviceQueueCreateInfo::default()
        .queue_family_index(queue_family_index)
        .queue_priorities(&queue_priorities);

    let device_create_info = ash::vk::DeviceCreateInfo::default()
        .queue_create_infos(std::slice::from_ref(&queue_create_info));

    // SAFETY: physical_device and device_create_info are valid for the duration of create_device.
    let device = unsafe {
        engine
            .instance
            .create_device(physical_device, &device_create_info, None)
            .expect("Device creation failed")
    };

    let shader = create_compute_shader(
        &device,
        filmic_engine::shaders::shader_bindings::passthrough::SOURCE,
    )
    .expect("Failed to create shader");
    drop(shader);

    let ycbcr_spv = include_bytes!(concat!(env!("OUT_DIR"), "/ycbcr_convert.spv"));
    let ycbcr_words: Vec<u32> = ycbcr_spv
        .as_chunks::<SPIRV_WORD_BYTES>()
        .0
        .iter()
        .copied()
        .map(u32::from_le_bytes)
        .collect();
    let ycbcr_info = ash::vk::ShaderModuleCreateInfo::default().code(&ycbcr_words);
    // SAFETY: ycbcr_info references valid SPIR-V words on the current stack frame.
    let ycbcr_module = unsafe {
        device
            .create_shader_module(&ycbcr_info, None)
            .expect("Failed to create YCbCr VkShaderModule from ycbcr_convert.tmpl.wgsl")
    };
    // SAFETY: ycbcr_module is not bound to any active pipeline and is destroyed once.
    unsafe {
        device.destroy_shader_module(ycbcr_module, None);
    }

    // SAFETY: All child Vulkan resources created on device have been destroyed.
    unsafe {
        device.destroy_device(None);
    }
}

#[test]
fn test_gpu_image_3d_allocation_and_staged_upload() {
    let engine = VulkanEngine::new().expect("Failed to create Vulkan Engine");
    let (physical_device, _) = engine
        .pick_physical_device()
        .expect("Failed to pick device");

    let queue_family_index = 0;
    let queue_priorities = [DEFAULT_QUEUE_PRIORITY];
    let queue_create_info = ash::vk::DeviceQueueCreateInfo::default()
        .queue_family_index(queue_family_index)
        .queue_priorities(&queue_priorities);

    let device_create_info = ash::vk::DeviceCreateInfo::default()
        .queue_create_infos(std::slice::from_ref(&queue_create_info));

    // SAFETY: physical_device and device_create_info are valid for the duration of create_device.
    let device = unsafe {
        engine
            .instance
            .create_device(physical_device, &device_create_info, None)
            .expect("Device creation failed")
    };

    let gpu_image = GpuImage3D::new(&engine.instance, physical_device, &device, LUT_TEST_SIZE)
        .expect("Failed to allocate 3D Image");

    let dummy_floats =
        vec![UNIT_FLOAT; (LUT_TEST_SIZE * LUT_TEST_SIZE * LUT_TEST_SIZE) as usize * RGBA_CHANNELS];

    // Direct write_data requires host-visible memory and LINEAR tiling.
    // On Apple (MoltenVK), 3D textures require OPTIMAL tiling and DEVICE_LOCAL memory,
    // so data is uploaded via write_data_staged below.
    if !cfg!(target_vendor = "apple") {
        let data_bytes = (dummy_floats.len() * size_of::<f32>()) as u64;
        gpu_image
            .write_data(&device, &dummy_floats, data_bytes)
            .expect("Direct write_data to 3D Image should succeed");
    }

    // SAFETY: Queue family 0 was requested with 1 queue in device_create_info.
    let queue = unsafe { device.get_device_queue(queue_family_index, 0) };
    let pool_info = ash::vk::CommandPoolCreateInfo::default()
        .queue_family_index(queue_family_index)
        .flags(ash::vk::CommandPoolCreateFlags::TRANSIENT);
    // SAFETY: pool_info is valid for the duration of create_command_pool.
    let command_pool = unsafe {
        device
            .create_command_pool(&pool_info, None)
            .expect("Command pool creation should succeed")
    };

    let upload_ctx = UploadContext {
        instance: &engine.instance,
        p_device: physical_device,
        device: &device,
        queue,
        command_pool,
    };
    gpu_image
        .write_data_staged(&upload_ctx, &dummy_floats, LUT_TEST_SIZE)
        .expect("Staged write_data_staged to 3D Image should succeed");

    // SAFETY: Staged upload has completed and waited on its fence before destroying command_pool.
    unsafe {
        device.destroy_command_pool(command_pool, None);
    }

    gpu_image.destroy(&device);

    // SAFETY: All child Vulkan resources created on device have been destroyed.
    unsafe {
        device.destroy_device(None);
    }
}
