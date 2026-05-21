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

        (engine, p_device, device, queue, command_pool)
    }

    #[test]
    fn test_vignette_falloff_curve() {
        let (engine, p_device, device, queue, command_pool) = setup_vulkan();
        let ctx = UploadContext {
            instance: &engine.instance,
            p_device,
            device: &device,
            queue,
            command_pool,
        };
        let pipeline = GpuPipeline::new(&engine.instance, p_device, &device).unwrap();

        let recipe = FilmRecipe {
            vignette_amount: 1.0,
            denoise_chroma: 0.0,
            smart_awb: false,
            is_raw: 0,
            ..Default::default()
        };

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
                val <= center_val.saturating_add(1), // +1 tolerance for 8-bit quantization + dithering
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
        let (engine, p_device, device, queue, command_pool) = setup_vulkan();
        let ctx = UploadContext {
            instance: &engine.instance,
            p_device,
            device: &device,
            queue,
            command_pool,
        };
        let pipeline = GpuPipeline::new(&engine.instance, p_device, &device).unwrap();

        let recipe = FilmRecipe {
            light_leak_intensity: 1.0,
            denoise_chroma: 0.0,
            smart_awb: false,
            is_raw: 0,
            ..Default::default()
        };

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
                (val_a as i32) + 1 >= val_b as i32, // +1 tolerance for 8-bit quantization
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
        let (engine, p_device, device, queue, command_pool) = setup_vulkan();
        let ctx = UploadContext {
            instance: &engine.instance,
            p_device,
            device: &device,
            queue,
            command_pool,
        };
        let pipeline = GpuPipeline::new(&engine.instance, p_device, &device).unwrap();

        let recipe = FilmRecipe {
            chromatic_aberration_amount: 1.0,
            denoise_chroma: 0.0,
            smart_awb: false,
            ..Default::default()
        };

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
        let (engine, p_device, device, queue, command_pool) = setup_vulkan();
        let ctx = UploadContext {
            instance: &engine.instance,
            p_device,
            device: &device,
            queue,
            command_pool,
        };
        let pipeline = GpuPipeline::new(&engine.instance, p_device, &device).unwrap();

        let recipe = FilmRecipe {
            lens_distortion_amount: -10.0,
            denoise_chroma: 0.0,
            smart_awb: false,
            ..Default::default()
        };

        // Create a black image with a white square in the center
        let mut raw_data = vec![0u8; (TEST_WIDTH * TEST_HEIGHT) as usize];
        let square_size = 150;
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

        let test_y = TEST_HEIGHT / 2;
        let mut found_outside = false;
        let mut found_inside_zero = false;

        println!("Center line values outside original square:");
        for x in 0..TEST_WIDTH {
            let idx = (test_y * TEST_WIDTH + x) as usize * 4;
            let val = result[idx];
            if x < start_x || x >= (start_x + square_size) {
                if val > 0 {
                    println!("  x={}: {}", x, val);
                    found_outside = true;
                }
            } else {
                if val == 0 {
                    println!("  x={} (inside): {}", x, val);
                    found_inside_zero = true;
                }
            }
        }

        println!(
            "Found outside: {}, Found inside zero: {}",
            found_outside, found_inside_zero
        );

        assert!(
            found_outside || found_inside_zero,
            "Lens distortion should have modified the square bounds!"
        );

        pipeline.destroy();
        unsafe {
            device.destroy_command_pool(command_pool, None);
            device.destroy_device(None);
        }
    }

    #[test]
    fn test_nlm_denoise_luma_spatial() {
        let (engine, p_device, device, queue, command_pool) = setup_vulkan();
        let ctx = UploadContext {
            instance: &engine.instance,
            p_device,
            device: &device,
            queue,
            command_pool,
        };
        let pipeline = GpuPipeline::new(&engine.instance, p_device, &device).unwrap();

        let recipe = FilmRecipe {
            denoise_luma: 1.0,
            denoise_chroma: 1.0,
            smart_awb: false,
            tonemap_mode: 0,
            ..Default::default()
        };

        // Checkerboard
        let mut raw_data = vec![0u8; (TEST_WIDTH * TEST_HEIGHT) as usize];
        for y in 0..TEST_HEIGHT {
            for x in 0..TEST_WIDTH {
                let idx = (y * TEST_WIDTH + x) as usize;
                raw_data[idx] = if (x + y) % 2 == 0 { 100 } else { 150 };
            }
        }

        let result = pipeline
            .process(&ctx, &raw_data, TEST_WIDTH, TEST_HEIGHT, &recipe, None)
            .unwrap();

        // Just ensure it processed without crashing, denoise uses shared memory
        // and complex math that might fail if not bound correctly.
        assert!(result.len() == (TEST_WIDTH * TEST_HEIGHT * 4) as usize);

        pipeline.destroy();
        unsafe {
            device.destroy_command_pool(command_pool, None);
            device.destroy_device(None);
        }
    }

    #[test]
    fn test_local_tonemapping_spatial() {
        let (engine, p_device, device, queue, command_pool) = setup_vulkan();
        let ctx = UploadContext {
            instance: &engine.instance,
            p_device,
            device: &device,
            queue,
            command_pool,
        };
        let pipeline = GpuPipeline::new(&engine.instance, p_device, &device).unwrap();

        let recipe = FilmRecipe {
            denoise_luma: 0.0,
            denoise_chroma: 0.0,
            smart_awb: false,
            tonemap_mode: 0, // AgX and local tonemapping
            ..Default::default()
        };

        let mut raw_data = vec![0u8; (TEST_WIDTH * TEST_HEIGHT) as usize];
        let half_w = TEST_WIDTH / 2;
        for y in 0..TEST_HEIGHT {
            for x in 0..TEST_WIDTH {
                let idx = (y * TEST_WIDTH + x) as usize;
                raw_data[idx] = if x < half_w { 50 } else { 200 };
            }
        }

        let result = pipeline
            .process(&ctx, &raw_data, TEST_WIDTH, TEST_HEIGHT, &recipe, None)
            .unwrap();

        assert!(result.len() == (TEST_WIDTH * TEST_HEIGHT * 4) as usize);

        pipeline.destroy();
        unsafe {
            device.destroy_command_pool(command_pool, None);
            device.destroy_device(None);
        }
    }
}
