use ash::vk;
use filmic_engine::vulkan::{engine::VulkanEngine, pipeline};

fn setup_vulkan() -> (VulkanEngine, ash::Device, vk::PhysicalDevice) {
    let engine = VulkanEngine::new().expect("Failed to create Vulkan Engine");
    let (p_device, _) = engine
        .pick_physical_device()
        .expect("Failed to locate GPU/CPU device");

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

    let device = unsafe { engine.instance.create_device(p_device, &create_info, None) }
        .expect("Failed to create logical device");

    (engine, device, p_device)
}

#[test]
fn test_wgsl_shader_compilation() {
    let (_engine, device, _) = setup_vulkan();

    let shaders_to_test = [
        ("grain", filmic_engine::shaders::GRAIN_SHADER_WGSL),
        ("lut", filmic_engine::shaders::LUT_SHADER_WGSL),
        ("demosaic", filmic_engine::shaders::DEMOSAIC_SHADER_WGSL),
        ("blur", filmic_engine::shaders::BLUR_SHADER_WGSL),
        ("film_grade", include_str!("../src/vulkan/film_grade.wgsl")),
    ];

    for (name, source) in shaders_to_test {
        let shader_module =
            pipeline::create_compute_shader(&device, source).expect("Failed to create shader");
        assert!(
            shader_module != vk::ShaderModule::null(),
            "Shader {} failed to compile",
            name
        );
        unsafe {
            device.destroy_shader_module(shader_module, None);
        }
    }

    unsafe {
        device.destroy_device(None);
    }
}
