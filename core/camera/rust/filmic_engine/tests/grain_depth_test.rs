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

    fn calculate_variance(data: &[u8]) -> f64 {
        let mean = data.iter().map(|&x| f64::from(x)).sum::<f64>() / data.len() as f64;
        data.iter()
            .map(|&x| {
                let diff = f64::from(x) - mean;
                diff * diff
            })
            .sum::<f64>()
            / data.len() as f64
    }

    fn calculate_channel_variance(data: &[u8], channel: usize) -> f64 {
        let channel_data: Vec<u8> = data
            .iter()
            .enumerate()
            .filter(|(i, _)| i % 4 == channel)
            .map(|(_, &x)| x)
            .collect();
        calculate_variance(&channel_data)
    }

    fn calculate_covariance(data_a: &[u8], data_b: &[u8]) -> f64 {
        assert_eq!(data_a.len(), data_b.len());
        let mean_a = data_a.iter().map(|&x| f64::from(x)).sum::<f64>() / data_a.len() as f64;
        let mean_b = data_b.iter().map(|&x| f64::from(x)).sum::<f64>() / data_b.len() as f64;

        data_a
            .iter()
            .zip(data_b.iter())
            .map(|(&x, &y)| (f64::from(x) - mean_a) * (f64::from(y) - mean_b))
            .sum::<f64>()
            / data_a.len() as f64
    }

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

        // Leaking references to make them 'static for UploadContext. This is a test, so it's fine.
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
    fn test_grain_amount_scale() {
        let (engine, p_device, device, _queue, command_pool, ctx) = setup_vulkan();
        let pipeline = GpuPipeline::new(&engine.instance, p_device, &device).unwrap();

        let mut recipe_1 = FilmRecipe::default();
        recipe_1.grain_amount = 0.01;
        recipe_1.grain_roughness = 1.0;
        recipe_1.denoise_chroma = 0.0;

        let mut recipe_2 = FilmRecipe::default();
        recipe_2.grain_amount = 0.02;
        recipe_2.grain_roughness = 1.0;
        recipe_2.denoise_chroma = 0.0;

        let mut recipe_3 = FilmRecipe::default();
        recipe_3.grain_amount = 0.03;
        recipe_3.grain_roughness = 1.0;
        recipe_3.denoise_chroma = 0.0;

        let raw_data = vec![TEST_GRAY_VALUE; (TEST_WIDTH * TEST_HEIGHT) as usize];

        let result_1 = pipeline
            .process(&ctx, &raw_data, TEST_WIDTH, TEST_HEIGHT, &recipe_1, None)
            .unwrap();
        let result_2 = pipeline
            .process(&ctx, &raw_data, TEST_WIDTH, TEST_HEIGHT, &recipe_2, None)
            .unwrap();
        let result_3 = pipeline
            .process(&ctx, &raw_data, TEST_WIDTH, TEST_HEIGHT, &recipe_3, None)
            .unwrap();

        let var_1 = calculate_channel_variance(&result_1, 0); // Red channel
        let var_2 = calculate_channel_variance(&result_2, 0);
        let var_3 = calculate_channel_variance(&result_3, 0);

        println!("Variance with amount 0.1: {}", var_1);
        println!("Variance with amount 0.2: {}", var_2);
        println!("Variance with amount 0.3: {}", var_3);

        assert!(var_2 > var_1, "Variance should increase with grain amount");
        assert!(var_3 > var_2, "Variance should increase with grain amount");

        pipeline.destroy();
        unsafe {
            device.destroy_command_pool(command_pool, None);
            device.destroy_device(None);
        }
    }

    #[test]
    fn test_grain_color_correlation() {
        let (engine, p_device, device, _queue, command_pool, ctx) = setup_vulkan();
        let pipeline = GpuPipeline::new(&engine.instance, p_device, &device).unwrap();

        let mut recipe_uncorrelated = FilmRecipe::default();
        recipe_uncorrelated.grain_amount = 0.2;
        recipe_uncorrelated.grain_roughness = 1.0;
        recipe_uncorrelated.grain_color_correlation = 0.0;
        recipe_uncorrelated.denoise_chroma = 0.0;

        let mut recipe_correlated = FilmRecipe::default();
        recipe_correlated.grain_amount = 0.2;
        recipe_correlated.grain_roughness = 1.0;
        recipe_correlated.grain_color_correlation = 1.0;
        recipe_correlated.denoise_chroma = 0.0;

        let raw_data = vec![TEST_GRAY_VALUE; (TEST_WIDTH * TEST_HEIGHT) as usize];

        let result_uncorrelated = pipeline
            .process(
                &ctx,
                &raw_data,
                TEST_WIDTH,
                TEST_HEIGHT,
                &recipe_uncorrelated,
                None,
            )
            .unwrap();
        let result_correlated = pipeline
            .process(
                &ctx,
                &raw_data,
                TEST_WIDTH,
                TEST_HEIGHT,
                &recipe_correlated,
                None,
            )
            .unwrap();

        let r_uncorrelated: Vec<u8> = result_uncorrelated
            .iter()
            .enumerate()
            .filter(|(i, _)| i % 4 == 0)
            .map(|(_, &x)| x)
            .collect();
        let g_uncorrelated: Vec<u8> = result_uncorrelated
            .iter()
            .enumerate()
            .filter(|(i, _)| i % 4 == 1)
            .map(|(_, &x)| x)
            .collect();

        let r_correlated: Vec<u8> = result_correlated
            .iter()
            .enumerate()
            .filter(|(i, _)| i % 4 == 0)
            .map(|(_, &x)| x)
            .collect();
        let g_correlated: Vec<u8> = result_correlated
            .iter()
            .enumerate()
            .filter(|(i, _)| i % 4 == 1)
            .map(|(_, &x)| x)
            .collect();

        let cov_uncorrelated = calculate_covariance(&r_uncorrelated, &g_uncorrelated);
        let cov_correlated = calculate_covariance(&r_correlated, &g_correlated);

        println!("Covariance uncorrelated: {}", cov_uncorrelated);
        println!("Covariance correlated: {}", cov_correlated);

        assert!(
            cov_correlated > cov_uncorrelated * 2.0,
            "Correlated grain should have higher covariance"
        );

        pipeline.destroy();
        unsafe {
            device.destroy_command_pool(command_pool, None);
            device.destroy_device(None);
        }
    }

    #[test]
    fn test_grain_luminance_curve() {
        let (engine, p_device, device, _queue, command_pool, ctx) = setup_vulkan();
        let pipeline = GpuPipeline::new(&engine.instance, p_device, &device).unwrap();

        let mut recipe = FilmRecipe::default();
        recipe.grain_amount = 0.02;
        recipe.grain_roughness = 1.0;
        recipe.denoise_chroma = 0.0;
        recipe.smart_awb = false;
        recipe.smart_exposure = false;

        // Create a gradient image
        let mut raw_data = vec![0u8; (TEST_WIDTH * TEST_HEIGHT) as usize];
        for y in 0..TEST_HEIGHT {
            for x in 0..TEST_WIDTH {
                let idx = (y * TEST_WIDTH + x) as usize;
                raw_data[idx] = (x as f32 / TEST_WIDTH as f32 * 255.0) as u8;
            }
        }

        let result = pipeline
            .process(&ctx, &raw_data, TEST_WIDTH, TEST_HEIGHT, &recipe, None)
            .unwrap();

        // Extract midtone region (center columns) and shadow/highlight regions (left/right columns)
        let mut midtone_pixels = Vec::new();
        let mut extreme_pixels = Vec::new();

        for y in 0..TEST_HEIGHT {
            for x in 0..TEST_WIDTH {
                let idx = (y * TEST_WIDTH + x) as usize * 4;
                let r = result[idx];

                if x > TEST_WIDTH / 4 && x < TEST_WIDTH * 3 / 4 {
                    midtone_pixels.push(r);
                } else {
                    extreme_pixels.push(r);
                }
            }
        }

        let var_midtone = calculate_variance(&midtone_pixels);
        let var_extreme = calculate_variance(&extreme_pixels);

        println!("Variance in midtones: {}", var_midtone);
        println!("Variance in extremes: {}", var_extreme);

        // This might fail if the gradient itself adds too much variance.
        // But since we are checking *horizontal* variance in small vertical strips, it should be mostly noise.
        // Let's check variance along vertical lines to isolate noise.

        fn calculate_vertical_variance(data: &[u8], width: u32, height: u32, x_col: u32) -> f64 {
            let mut col_data = Vec::new();
            for y in 0..height {
                let idx = (y * width + x_col) as usize * 4;
                col_data.push(data[idx]);
            }
            calculate_variance(&col_data)
        }

        let var_mid = calculate_vertical_variance(&result, TEST_WIDTH, TEST_HEIGHT, TEST_WIDTH / 2);
        let var_shadow =
            calculate_vertical_variance(&result, TEST_WIDTH, TEST_HEIGHT, TEST_WIDTH / 10);
        let var_highlight =
            calculate_vertical_variance(&result, TEST_WIDTH, TEST_HEIGHT, TEST_WIDTH * 9 / 10);

        println!("Vertical Variance mid: {}", var_mid);
        println!("Vertical Variance shadow: {}", var_shadow);
        println!("Vertical Variance highlight: {}", var_highlight);

        assert!(
            var_mid > var_shadow,
            "Midtones should have more grain than shadows"
        );
        assert!(
            var_mid > var_highlight,
            "Midtones should have more grain than highlights"
        );

        pipeline.destroy();
        unsafe {
            device.destroy_command_pool(command_pool, None);
            device.destroy_device(None);
        }
    }

    #[test]
    fn test_grain_performance() {
        let (engine, p_device, device, _queue, command_pool, ctx) = setup_vulkan();
        let pipeline = GpuPipeline::new(&engine.instance, p_device, &device).unwrap();

        let mut recipe = FilmRecipe::default();
        recipe.grain_amount = 0.2;

        let raw_data = vec![TEST_GRAY_VALUE; (TEST_WIDTH * TEST_HEIGHT) as usize];

        let start = std::time::Instant::now();
        let iterations = 10;
        for _ in 0..iterations {
            let _ = pipeline
                .process(&ctx, &raw_data, TEST_WIDTH, TEST_HEIGHT, &recipe, None)
                .unwrap();
        }
        let duration = start.elapsed();
        println!(
            "Average time for grain process: {:?}",
            duration / iterations
        );

        pipeline.destroy();
        unsafe {
            device.destroy_command_pool(command_pool, None);
            device.destroy_device(None);
        }
    }
}
