#[cfg(test)]
mod tests {
    use ash::{Instance, vk};

    use crate::vulkan::engine::VulkanEngine;

    /// Returns `true` if the device supports our `PushConstants` struct size.
    fn device_supports_push_constants(instance: &Instance, pdevice: vk::PhysicalDevice) -> bool {
        crate::vulkan::pipeline::ComputeDispatcher::validate_push_constants_size(instance, pdevice)
            .is_ok()
    }

    #[test]
    fn test_vulkan_initialization() {
        let engine = VulkanEngine::new().expect("Vulkan should be available on this host");

        let pdevice = engine.pick_physical_device();

        let (pdevice, name) = pdevice.expect("Failed to pick physical device");
        println!("Picked physical device: {name}");

        let queue_priorities = [1.0];
        let queue_create_info = vk::DeviceQueueCreateInfo::default()
            .queue_family_index(0)
            .queue_priorities(&queue_priorities);

        let device_create_info = vk::DeviceCreateInfo::default()
            .queue_create_infos(std::slice::from_ref(&queue_create_info));

        // SAFETY: `pdevice` is a valid physical device and `device_create_info` is properly initialized.
        let device = unsafe {
            engine
                .instance
                .create_device(pdevice, &device_create_info, None)
        };

        let device = device.expect("Failed to create logical device");

        // SAFETY: `device` is a valid logical device and all GPU work has completed.
        unsafe {
            device.destroy_device(None);
        }
    }

    #[test]
    fn test_color_space_transforms() {
        let engine = VulkanEngine::new().expect("Vulkan should be available on this host");
        let (p_device, _) = engine.pick_physical_device().unwrap();

        let queue_family_index = 0;
        let queue_priorities = [1.0];
        let queue_create_info = vk::DeviceQueueCreateInfo::default()
            .queue_family_index(queue_family_index)
            .queue_priorities(&queue_priorities);

        let device_create_info = vk::DeviceCreateInfo::default()
            .queue_create_infos(std::slice::from_ref(&queue_create_info));

        // SAFETY: `p_device` is a valid physical device and `device_create_info` is properly initialized.
        let device = unsafe {
            engine
                .instance
                .create_device(p_device, &device_create_info, None)
        }
        .unwrap();
        // SAFETY: `device` is valid and queue family 0 with index 0 was requested at creation.
        let queue = unsafe { device.get_device_queue(queue_family_index, 0) };

        let original_pixels: Vec<f32> = vec![0.2, 0.5, 0.8, 1.0];
        // Test buffers are a handful of floats — always fits in u64.
        #[allow(clippy::cast_possible_truncation)]
        let size_in_bytes = (original_pixels.len() * size_of::<f32>()) as u64;

        let gpu_buffer = crate::vulkan::memory::GpuBuffer::new(
            &engine.instance,
            p_device,
            &device,
            size_in_bytes,
            vk::BufferUsageFlags::STORAGE_BUFFER,
        )
        .unwrap();
        gpu_buffer.write_data(&device, &original_pixels).unwrap();

        if !device_supports_push_constants(&engine.instance, p_device) {
            eprintln!("SKIPPED: device push constants limit too small for PushConstants struct");
            gpu_buffer.destroy(&device);
            // SAFETY: No GPU work was submitted, safe to destroy.
            unsafe {
                device.destroy_device(None);
            }
            return;
        }

        let wgsl_code =
            crate::shaders::shader_bindings::embedded::isolated_color_test::Params { mode: 0 }
                .expand()
                .expect("Failed to render isolated_color_test(mode=0)");
        let shader_module = crate::vulkan::pipeline::create_compute_shader(&device, &wgsl_code)
            .expect("Failed to create shader");

        let compute_dispatcher = crate::vulkan::pipeline::ComputeDispatcher::new(
            &engine.instance,
            p_device,
            &device,
            &shader_module,
            gpu_buffer.buffer,
            size_in_bytes,
        )
        .expect("Failed to build compute pipeline context");
        drop(shader_module);

        let push_constants = crate::vulkan::pipeline::PushConstants::default();

        compute_dispatcher
            .dispatch(
                &device,
                queue,
                queue_family_index,
                &crate::vulkan::pipeline::DispatchWorkgroups { x: 4, y: 1, z: 1 },
                &push_constants,
            )
            .expect("Failed to dispatch compute workload!");

        let output_pixels: Vec<f32> = gpu_buffer
            .read_data(&device, original_pixels.len())
            .unwrap();

        let tolerance = 0.001;
        assert!((output_pixels[0] - 0.0331).abs() < tolerance);
        assert!((output_pixels[1] - 0.2140).abs() < tolerance);
        assert!((output_pixels[2] - 0.6038).abs() < tolerance);

        println!("SUCCESS! Color space transformation (sRGB to linear) verified on GPU!");

        compute_dispatcher.destroy(&device);
        gpu_buffer.destroy(&device);
        // SAFETY: `device` is a valid logical device and all GPU work has completed.
        unsafe {
            device.destroy_device(None);
        }
    }

    #[test]
    fn test_halation_blending() {
        let engine = VulkanEngine::new().expect("Vulkan should be available on this host");
        let (p_device, _) = engine.pick_physical_device().unwrap();

        let queue_family_index = 0;
        let queue_priorities = [1.0];
        let queue_create_info = vk::DeviceQueueCreateInfo::default()
            .queue_family_index(queue_family_index)
            .queue_priorities(&queue_priorities);

        let device_create_info = vk::DeviceCreateInfo::default()
            .queue_create_infos(std::slice::from_ref(&queue_create_info));

        // SAFETY: `p_device` is a valid physical device and `device_create_info` is properly initialized.
        let device = unsafe {
            engine
                .instance
                .create_device(p_device, &device_create_info, None)
        }
        .unwrap();
        // SAFETY: `device` is valid and queue family 0 with index 0 was requested at creation.
        let queue = unsafe { device.get_device_queue(queue_family_index, 0) };

        // Test a highlight pixel (0.9, 0.9, 0.9) where luma > 0.6
        let original_pixels: Vec<f32> = vec![0.9, 0.9, 0.9, 1.0];
        // Test buffers are a handful of floats — always fits in u64.
        #[allow(clippy::cast_possible_truncation)]
        let size_in_bytes = (original_pixels.len() * size_of::<f32>()) as u64;

        let gpu_buffer = crate::vulkan::memory::GpuBuffer::new(
            &engine.instance,
            p_device,
            &device,
            size_in_bytes,
            vk::BufferUsageFlags::STORAGE_BUFFER,
        )
        .unwrap();
        gpu_buffer.write_data(&device, &original_pixels).unwrap();

        if !device_supports_push_constants(&engine.instance, p_device) {
            eprintln!("SKIPPED: device push constants limit too small for PushConstants struct");
            gpu_buffer.destroy(&device);
            // SAFETY: No GPU work was submitted, safe to destroy.
            unsafe {
                device.destroy_device(None);
            }
            return;
        }

        let wgsl_code =
            crate::shaders::shader_bindings::embedded::isolated_color_test::Params { mode: 1 }
                .expand()
                .expect("Failed to render isolated_color_test(mode=1)");
        let shader_module = crate::vulkan::pipeline::create_compute_shader(&device, &wgsl_code)
            .expect("Failed to create shader");

        let compute_dispatcher = crate::vulkan::pipeline::ComputeDispatcher::new(
            &engine.instance,
            p_device,
            &device,
            &shader_module,
            gpu_buffer.buffer,
            size_in_bytes,
        )
        .expect("Failed to build compute pipeline context");
        drop(shader_module);

        let push_constants = crate::vulkan::pipeline::PushConstants::default();

        compute_dispatcher
            .dispatch(
                &device,
                queue,
                queue_family_index,
                &crate::vulkan::pipeline::DispatchWorkgroups { x: 1, y: 1, z: 1 },
                &push_constants,
            )
            .expect("Failed to dispatch compute workload!");

        let output_pixels: Vec<f32> = gpu_buffer
            .read_data(&device, original_pixels.len())
            .unwrap();

        // blurred_luma = 0.9 -> bloom = (0.9 - 0.6) * 1.0 * 0.7 = 0.21
        // R = 0.9 + 0.21 = 1.11
        // G = 0.9 + 0.0525 = 0.9525
        // B = 0.9
        let tolerance = 0.001;
        assert!((output_pixels[0] - 1.11).abs() < tolerance);
        assert!((output_pixels[1] - 0.9525).abs() < tolerance);
        assert!((output_pixels[2] - 0.9).abs() < tolerance);

        println!("SUCCESS! Halation blending (warm highlight bloom) verified on GPU!");

        compute_dispatcher.destroy(&device);
        gpu_buffer.destroy(&device);
        // SAFETY: `device` is a valid logical device and all GPU work has completed.
        unsafe {
            device.destroy_device(None);
        }
    }

    #[test]
    fn test_hsl_shifts() {
        let engine = VulkanEngine::new().expect("Vulkan should be available on this host");
        let (p_device, _) = engine.pick_physical_device().unwrap();

        let queue_family_index = 0;
        let queue_priorities = [1.0];
        let queue_create_info = vk::DeviceQueueCreateInfo::default()
            .queue_family_index(queue_family_index)
            .queue_priorities(&queue_priorities);

        let device_create_info = vk::DeviceCreateInfo::default()
            .queue_create_infos(std::slice::from_ref(&queue_create_info));

        // SAFETY: `p_device` is a valid physical device and `device_create_info` is properly initialized.
        let device = unsafe {
            engine
                .instance
                .create_device(p_device, &device_create_info, None)
        }
        .unwrap();
        // SAFETY: `device` is valid and queue family 0 with index 0 was requested at creation.
        let queue = unsafe { device.get_device_queue(queue_family_index, 0) };

        let original_pixels: Vec<f32> = vec![0.2, 0.4, 0.6, 1.0];
        // Test buffers are a handful of floats — always fits in u64.
        #[allow(clippy::cast_possible_truncation)]
        let size_in_bytes = (original_pixels.len() * size_of::<f32>()) as u64;

        let gpu_buffer = crate::vulkan::memory::GpuBuffer::new(
            &engine.instance,
            p_device,
            &device,
            size_in_bytes,
            vk::BufferUsageFlags::STORAGE_BUFFER,
        )
        .unwrap();
        gpu_buffer.write_data(&device, &original_pixels).unwrap();

        if !device_supports_push_constants(&engine.instance, p_device) {
            eprintln!("SKIPPED: device push constants limit too small for PushConstants struct");
            gpu_buffer.destroy(&device);
            // SAFETY: No GPU work was submitted, safe to destroy.
            unsafe {
                device.destroy_device(None);
            }
            return;
        }

        let wgsl_code =
            crate::shaders::shader_bindings::embedded::isolated_color_test::Params { mode: 2 }
                .expand()
                .expect("Failed to render isolated_color_test(mode=2)");
        let shader_module = crate::vulkan::pipeline::create_compute_shader(&device, &wgsl_code)
            .expect("Failed to create shader");

        let compute_dispatcher = crate::vulkan::pipeline::ComputeDispatcher::new(
            &engine.instance,
            p_device,
            &device,
            &shader_module,
            gpu_buffer.buffer,
            size_in_bytes,
        )
        .expect("Failed to build compute pipeline context");
        drop(shader_module);

        let push_constants = crate::vulkan::pipeline::PushConstants::default();

        compute_dispatcher
            .dispatch(
                &device,
                queue,
                queue_family_index,
                &crate::vulkan::pipeline::DispatchWorkgroups { x: 1, y: 1, z: 1 },
                &push_constants,
            )
            .expect("Failed to dispatch compute workload!");

        let output_pixels: Vec<f32> = gpu_buffer
            .read_data(&device, original_pixels.len())
            .unwrap();

        // luma = 0.2*0.2126 + 0.4*0.7152 + 0.6*0.0722 = 0.0425 + 0.2861 + 0.0433 = 0.3719
        // R = 0.3719 + (0.2 - 0.3719)*2.0 = 0.3719 - 0.3438 = 0.028
        let tolerance = 0.005;
        assert!((output_pixels[0] - 0.028).abs() < tolerance);

        println!("SUCCESS! HSL/Saturation shift verified on GPU!");

        compute_dispatcher.destroy(&device);
        gpu_buffer.destroy(&device);
        // SAFETY: `device` is a valid logical device and all GPU work has completed.
        unsafe {
            device.destroy_device(None);
        }
    }
}
