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
        (
            "grain",
            filmic_engine::vulkan::shader_bindings::grain::SOURCE,
        ),
        ("lut", filmic_engine::vulkan::shader_bindings::lut::SOURCE),
        (
            "demosaic",
            filmic_engine::vulkan::shader_bindings::demosaic::SOURCE,
        ),
        ("blur", filmic_engine::vulkan::shader_bindings::blur::SOURCE),
        (
            "film_grade_preview",
            filmic_engine::vulkan::shader_bindings::film_grade_image_preview::SOURCE,
        ),
        (
            "film_grade_capture",
            filmic_engine::vulkan::shader_bindings::film_grade_image_capture::SOURCE,
        ),
    ];

    for (name, source) in shaders_to_test {
        let shader_module =
            pipeline::create_compute_shader(&device, source).expect("Failed to create shader");
        assert!(
            shader_module.module() != vk::ShaderModule::null(),
            "Shader {} failed to compile",
            name
        );
        // Shader module is automatically destroyed when shader_module goes out of scope.
    }

    unsafe {
        device.destroy_device(None);
    }
}
