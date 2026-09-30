use ash::vk;
use filmic_engine::vulkan::{engine::VulkanEngine, pipeline};

fn setup_vulkan() -> (VulkanEngine, ash::Device, vk::PhysicalDevice) {
    let engine = VulkanEngine::new().expect("Failed to create Vulkan Engine");
    let (p_device, _) = engine
        .pick_physical_device()
        .expect("Failed to locate GPU/CPU device");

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
    let device = unsafe { engine.instance.create_device(p_device, &create_info, None) }
        .expect("Failed to create logical device");

    (engine, device, p_device)
}

#[test]
fn test_wgsl_shader_compilation() {
    let (_engine, device, _) = setup_vulkan();

    let shaders_to_test = [
        (
            "demosaic",
            filmic_engine::vulkan::shader_bindings::demosaic::SOURCE,
        ),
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
            "Shader {name} failed to compile",
        );
        // Shader module is automatically destroyed when shader_module goes out of scope.
    }

    // SAFETY: All shader modules created from device have been dropped and destroyed.
    unsafe {
        device.destroy_device(None);
    }
}
