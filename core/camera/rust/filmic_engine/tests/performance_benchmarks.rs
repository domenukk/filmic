#[cfg(test)]
mod tests {
    use ash::vk;
    use filmic_engine::{
        recipe::FilmRecipe,
        vulkan::{engine::VulkanEngine, gpu_pipeline::GpuPipeline, memory::UploadContext},
    };

    const BENCH_WIDTH: u32 = 1920;
    const BENCH_HEIGHT: u32 = 1080;

    fn setup_vulkan() -> (
        VulkanEngine,
        vk::PhysicalDevice,
        ash::Device,
        vk::Queue,
        vk::CommandPool,
        UploadContext<'static>,
    ) {
        let engine = VulkanEngine::new().expect("No Vulkan instance");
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
    fn benchmark_full_pipeline_processing() {
        let (engine, p_device, device, _queue, command_pool, ctx) = setup_vulkan();
        let pipeline = GpuPipeline::new(&engine.instance, p_device, &device).unwrap();

        let recipe = FilmRecipe {
            is_raw: 1,
            denoise_chroma: 0.02,
            denoise_luma: 0.02,
            clarity: 0.3,
            sharpening: 0.5,
            grain_amount: 0.02,
            grain_roughness: 1.0,
            halation_amount: 0.1,
            chromatic_aberration_amount: 0.05,
            lens_distortion_amount: 0.02,
            tonemap_mode: 1, // ACES
            ..Default::default()
        };

        // Create a mock 16-bit DNG float Bayer raw input (width * height floats)
        let raw_data = vec![128u8; (BENCH_WIDTH * BENCH_HEIGHT * 2) as usize];

        // Warm-up to compile shader pipelines and cache them
        let _ = pipeline
            .process(&ctx, &raw_data, BENCH_WIDTH, BENCH_HEIGHT, &recipe, None)
            .unwrap();

        println!("--- Starting Performance Benchmarks ---");
        let start = std::time::Instant::now();
        let iterations = 15;
        for _ in 0..iterations {
            let _ = pipeline
                .process(&ctx, &raw_data, BENCH_WIDTH, BENCH_HEIGHT, &recipe, None)
                .unwrap();
        }
        let duration = start.elapsed();
        let avg_duration = duration / iterations;
        println!(
            "BENCHMARK SUCCESSFUL: Full 1080p Raw Processing Pipeline (MHC Demosaic, CAS Sharpening, NLM Bilateral Denoising, Clarity, Grain, CA Correction, Lens Distortion, ACES Tonemapping) took on average: {:?}",
            avg_duration
        );

        pipeline.destroy();
        unsafe {
            device.destroy_command_pool(command_pool, None);
            device.destroy_device(None);
        }
    }
}
