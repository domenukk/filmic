#[cfg(test)]
mod tests {
    use ash::vk;
    use filmic_engine::{
        recipe::FilmRecipe,
        vulkan::{engine::VulkanEngine, gpu_pipeline::GpuPipeline, memory::UploadContext},
    };

    const TEST_WIDTH: u32 = 256;
    const TEST_HEIGHT: u32 = 256;
    const TEST_GRAY_VALUE: u8 = 128;
    const TEST_WHITE_VALUE: u8 = 255;

    fn setup_vulkan() -> (
        VulkanEngine,
        vk::PhysicalDevice,
        ash::Device,
        vk::Queue,
        vk::CommandPool,
        UploadContext<'static>,
    ) {
        let engine = VulkanEngine::new().expect("No vulkan instance");
        let (p_device, _) = engine.pick_physical_device().unwrap();

        let queue_family_index = 0;
        let queue_info = vk::DeviceQueueCreateInfo::builder()
            .queue_family_index(queue_family_index)
            .queue_priorities(&[1.0])
            .build();
        let create_info =
            vk::DeviceCreateInfo::builder().queue_create_infos(std::slice::from_ref(&queue_info));
        let device =
            unsafe { engine.instance.create_device(p_device, &create_info, None) }.unwrap();
        let queue = unsafe { device.get_device_queue(queue_family_index, 0) };

        let pool_info = vk::CommandPoolCreateInfo::builder()
            .queue_family_index(queue_family_index)
            .flags(vk::CommandPoolCreateFlags::TRANSIENT);
        let command_pool = unsafe { device.create_command_pool(&pool_info, None) }.unwrap();

        let instance_ref = Box::leak(Box::new(engine.instance.clone()));
        let device_ref = Box::leak(Box::new(device.clone()));

        let ctx = UploadContext {
            instance: instance_ref,
            p_device,
            device: device_ref,
            queue,
            command_pool,
        };

        (engine, p_device, device, queue, command_pool, ctx)
    }

    #[test]
    fn test_vignette_falloff_curve() {
        let (engine, p_device, device, _queue, command_pool, ctx) = setup_vulkan();
        let pipeline = GpuPipeline::new(&engine.instance, p_device, &device).unwrap();

        let mut recipe = FilmRecipe::default();
        recipe.vignette_amount = 1.0;
        recipe.denoise_chroma = 0.0;
        recipe.smart_awb = false;

        let raw_data = vec![TEST_WHITE_VALUE; (TEST_WIDTH * TEST_HEIGHT) as usize];

        let result = pipeline
            .process(&ctx, &raw_data, TEST_WIDTH, TEST_HEIGHT, &recipe, None)
            .unwrap();

        // Check values along the horizontal center line
        let cy = TEST_HEIGHT / 2;
        let mut center_line_vals = Vec::new();
        for x in 0..TEST_WIDTH {
            let idx = (cy * TEST_WIDTH + x) as usize * 4;
            center_line_vals.push(result[idx]); // Red channel
        }

        // Center pixel should be brightest
        let center_x = TEST_WIDTH / 2;
        let center_val = center_line_vals[center_x as usize];

        // Check falloff towards left edge
        for x in 0..center_x {
            let val = center_line_vals[x as usize];
            assert!(
                val <= center_val,
                "Vignette should fall off towards edges! x: {}, val: {}, center: {}",
                x,
                val,
                center_val
            );
        }

        // Check symmetry
        for x in 0..center_x {
            let left_val = center_line_vals[x as usize];
            let right_val = center_line_vals[(TEST_WIDTH - 1 - x) as usize];
            // They should be close, allow small difference due to float precision in shader
            assert!(
                (left_val as i32 - right_val as i32).abs() <= 2,
                "Vignette should be symmetric! x: {}, left: {}, right: {}",
                x,
                left_val,
                right_val
            );
        }

        pipeline.destroy();
        unsafe {
            device.destroy_command_pool(command_pool, None);
            device.destroy_device(None);
        }
    }

    #[test]
    fn test_light_leak_falloff_curve() {
        let (engine, p_device, device, _queue, command_pool, ctx) = setup_vulkan();
        let pipeline = GpuPipeline::new(&engine.instance, p_device, &device).unwrap();

        let mut recipe = FilmRecipe::default();
        recipe.light_leak_intensity = 1.0;
        recipe.denoise_chroma = 0.0;
        recipe.smart_awb = false;

        let raw_data = vec![TEST_GRAY_VALUE; (TEST_WIDTH * TEST_HEIGHT) as usize];

        let result = pipeline
            .process(&ctx, &raw_data, TEST_WIDTH, TEST_HEIGHT, &recipe, None)
            .unwrap();

        // Check values along the horizontal center line
        let cy = TEST_HEIGHT / 2;
        let mut center_line_vals = Vec::new();
        for x in 0..TEST_WIDTH {
            let idx = (cy * TEST_WIDTH + x) as usize * 4;
            center_line_vals.push(result[idx]); // Red channel
        }

        // Left edge should be brightest
        let left_val = center_line_vals[0];
        let right_val = center_line_vals[(TEST_WIDTH - 1) as usize];

        assert!(
            left_val > right_val,
            "Light leak should brighten left edge more than right!"
        );

        // Verify monotonic falloff towards right
        for x in 0..(TEST_WIDTH - 1) {
            let val_a = center_line_vals[x as usize];
            let val_b = center_line_vals[(x + 1) as usize];
            assert!(
                val_a >= val_b,
                "Light leak should fall off monotonically towards right! x: {}, a: {}, b: {}",
                x,
                val_a,
                val_b
            );
        }

        pipeline.destroy();
        unsafe {
            device.destroy_command_pool(command_pool, None);
            device.destroy_device(None);
        }
    }

    #[test]
    fn test_chromatic_aberration_separation() {
        let (engine, p_device, device, _queue, command_pool, ctx) = setup_vulkan();
        let pipeline = GpuPipeline::new(&engine.instance, p_device, &device).unwrap();

        let mut recipe = FilmRecipe::default();
        recipe.chromatic_aberration_amount = 1.0;
        recipe.denoise_chroma = 0.0;
        recipe.smart_awb = false;

        // Create a black image with a white square in the center
        let mut raw_data = vec![0u8; (TEST_WIDTH * TEST_HEIGHT) as usize];
        let square_size = 50;
        let start_x = TEST_WIDTH / 2 - square_size / 2;
        let start_y = TEST_HEIGHT / 2 - square_size / 2;
        for y in start_y..(start_y + square_size) {
            for x in start_x..(start_x + square_size) {
                let idx = (y * TEST_WIDTH + x) as usize;
                raw_data[idx] = 255;
            }
        }

        let result = pipeline
            .process(&ctx, &raw_data, TEST_WIDTH, TEST_HEIGHT, &recipe, None)
            .unwrap();

        let test_x = start_x + square_size + 2; // A few pixels outside right edge
        let test_y = TEST_HEIGHT / 2;
        let idx = (test_y * TEST_WIDTH + test_x) as usize * 4;

        let r_val = result[idx];
        let g_val = result[idx + 1];
        let b_val = result[idx + 2];

        println!(
            "At x={}, y={}: R={}, G={}, B={}",
            test_x, test_y, r_val, g_val, b_val
        );

        // R should be greater than B because it samples from closer to center (inside square)
        assert!(
            r_val >= b_val,
            "R should be greater than B due to shift towards center!"
        );

        pipeline.destroy();
        unsafe {
            device.destroy_command_pool(command_pool, None);
            device.destroy_device(None);
        }
    }

    #[test]
    fn test_lens_distortion_movement() {
        let (engine, p_device, device, _queue, command_pool, ctx) = setup_vulkan();
        let pipeline = GpuPipeline::new(&engine.instance, p_device, &device).unwrap();

        let mut recipe = FilmRecipe::default();
        recipe.lens_distortion_amount = -2.0;
        recipe.denoise_chroma = 0.0;
        recipe.smart_awb = false;

        // Create a black image with a white square in the center
        let mut raw_data = vec![0u8; (TEST_WIDTH * TEST_HEIGHT) as usize];
        let square_size = 100;
        let start_x = TEST_WIDTH / 2 - square_size / 2;
        let start_y = TEST_HEIGHT / 2 - square_size / 2;
        for y in start_y..(start_y + square_size) {
            for x in start_x..(start_x + square_size) {
                let idx = (y * TEST_WIDTH + x) as usize;
                raw_data[idx] = 255;
            }
        }

        let result = pipeline
            .process(&ctx, &raw_data, TEST_WIDTH, TEST_HEIGHT, &recipe, None)
            .unwrap();

        let test_x = start_x + square_size + 5;
        let test_y = TEST_HEIGHT / 2;
        let idx = (test_y * TEST_WIDTH + test_x) as usize * 4;

        let val = result[idx];

        println!("At x={}, y={} (distorted): {}", test_x, test_y, val);

        assert!(
            val > 0,
            "Lens distortion should have pushed white pixels outwards!"
        );

        pipeline.destroy();
        unsafe {
            device.destroy_command_pool(command_pool, None);
            device.destroy_device(None);
        }
    }
}
