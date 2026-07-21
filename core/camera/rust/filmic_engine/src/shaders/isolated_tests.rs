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
        let queue_create_info = vk::DeviceQueueCreateInfo::builder()
            .queue_family_index(0)
            .queue_priorities(&queue_priorities);

        let device_create_info = vk::DeviceCreateInfo::builder()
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
        let queue_create_info = vk::DeviceQueueCreateInfo::builder()
            .queue_family_index(queue_family_index)
            .queue_priorities(&queue_priorities);

        let device_create_info = vk::DeviceCreateInfo::builder()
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

        let wgsl_code = r"
@group(0) @binding(0) var<storage, read_write> data: array<f32>;

fn srgb_to_linear(c: f32) -> f32 {
    if (c <= 0.04045) {
        return c / 12.92;
    } else {
        return pow((c + 0.055) / 1.055, 2.4);
    }
}

@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let idx = global_id.x;
    if (idx >= 4u) { return; }
    data[idx] = srgb_to_linear(data[idx]);
}
";
        let shader_module = crate::vulkan::pipeline::create_compute_shader(&device, wgsl_code)
            .expect("Failed to create shader");

        if !device_supports_push_constants(&engine.instance, p_device) {
            eprintln!("SKIPPED: device push constants limit too small for PushConstants struct");
            gpu_buffer.destroy(&device);
            // SAFETY: No GPU work was submitted, safe to destroy.
            unsafe {
                device.destroy_device(None);
            }
            return;
        }

        let compute_dispatcher = crate::vulkan::pipeline::ComputeDispatcher::new(
            &engine.instance,
            p_device,
            &device,
            &shader_module,
            gpu_buffer.buffer,
            size_in_bytes,
        )
        .expect("Failed to build compute pipeline context");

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
        let queue_create_info = vk::DeviceQueueCreateInfo::builder()
            .queue_family_index(queue_family_index)
            .queue_priorities(&queue_priorities);

        let device_create_info = vk::DeviceCreateInfo::builder()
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

        let wgsl_code = r"
@group(0) @binding(0) var<storage, read_write> data: array<f32>;

fn apply_halation(color: vec3<f32>, blurred_luma: f32, amount: f32) -> vec3<f32> {
    if (amount <= 0.0) {
        return color;
    }
    if (blurred_luma > 0.6) {
        let bloom = (blurred_luma - 0.6) * amount * 0.7;
        return vec3<f32>(color.r + bloom, color.g + bloom * 0.25, color.b);
    }
    return color;
}

@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    if (global_id.x > 0u) { return; }
    let c = vec3<f32>(data[0], data[1], data[2]);
    let halation = apply_halation(c, 0.9, 1.0);
    data[0] = halation.r;
    data[1] = halation.g;
    data[2] = halation.b;
}
";
        let shader_module = crate::vulkan::pipeline::create_compute_shader(&device, wgsl_code)
            .expect("Failed to create shader");

        if !device_supports_push_constants(&engine.instance, p_device) {
            eprintln!("SKIPPED: device push constants limit too small for PushConstants struct");
            gpu_buffer.destroy(&device);
            // SAFETY: No GPU work was submitted, safe to destroy.
            unsafe {
                device.destroy_device(None);
            }
            return;
        }

        let compute_dispatcher = crate::vulkan::pipeline::ComputeDispatcher::new(
            &engine.instance,
            p_device,
            &device,
            &shader_module,
            gpu_buffer.buffer,
            size_in_bytes,
        )
        .expect("Failed to build compute pipeline context");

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
        let queue_create_info = vk::DeviceQueueCreateInfo::builder()
            .queue_family_index(queue_family_index)
            .queue_priorities(&queue_priorities);

        let device_create_info = vk::DeviceCreateInfo::builder()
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

        let wgsl_code = r"
@group(0) @binding(0) var<storage, read_write> data: array<f32>;

fn apply_saturation(color: vec3<f32>, saturation: f32) -> vec3<f32> {
    let luma = dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
    return vec3<f32>(luma) + (color - vec3<f32>(luma)) * saturation;
}

@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    if (global_id.x > 0u) { return; }
    let c = vec3<f32>(data[0], data[1], data[2]);
    let sat = apply_saturation(c, 2.0);
    data[0] = sat.r;
    data[1] = sat.g;
    data[2] = sat.b;
}
";
        let shader_module = crate::vulkan::pipeline::create_compute_shader(&device, wgsl_code)
            .expect("Failed to create shader");

        if !device_supports_push_constants(&engine.instance, p_device) {
            eprintln!("SKIPPED: device push constants limit too small for PushConstants struct");
            gpu_buffer.destroy(&device);
            // SAFETY: No GPU work was submitted, safe to destroy.
            unsafe {
                device.destroy_device(None);
            }
            return;
        }

        let compute_dispatcher = crate::vulkan::pipeline::ComputeDispatcher::new(
            &engine.instance,
            p_device,
            &device,
            &shader_module,
            gpu_buffer.buffer,
            size_in_bytes,
        )
        .expect("Failed to build compute pipeline context");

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
