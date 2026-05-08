#[cfg(test)]
mod tests {
    use ash::vk;

    use crate::vulkan::engine::VulkanEngine;

    #[test]
    #[ignore = "Requires Vulkan/MoltenVK"]
    fn test_vulkan_initialization() {
        let engine = VulkanEngine::new().expect("Vulkan should be available on this host");

        let pdevice = engine.pick_physical_device();
        assert!(
            pdevice.is_ok(),
            "Failed to pick physical device: {:?}",
            pdevice.err()
        );
        let (pdevice, name) = pdevice.unwrap();
        println!("Picked physical device: {}", name);

        let queue_priorities = [1.0];
        let queue_create_info = vk::DeviceQueueCreateInfo::builder()
            .queue_family_index(0)
            .queue_priorities(&queue_priorities);

        let device_create_info = vk::DeviceCreateInfo::builder()
            .queue_create_infos(std::slice::from_ref(&queue_create_info));

        let device = unsafe {
            engine
                .instance
                .create_device(pdevice, &device_create_info, None)
        };

        assert!(
            device.is_ok(),
            "Failed to create logical device: {:?}",
            device.err()
        );
        let device = device.unwrap();

        unsafe {
            device.destroy_device(None);
        }
    }
}
