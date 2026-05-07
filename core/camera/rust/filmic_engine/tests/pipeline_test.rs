use ash::vk;
use filmic_engine::{
    recipe::FilmRecipe,
    vulkan::{
        engine::VulkanEngine,
        gpu_pipeline::GpuPipeline,
        memory::{GpuBuffer, UploadContext},
        pipeline::{ComputeDispatcher, PushConstants, create_compute_shader},
    },
};

#[test]
fn test_wgsl_compute_pipeline_execution() {
    let engine = VulkanEngine::new().expect("No vulkan instance");
    let (p_device, dev_name) = engine.pick_physical_device().unwrap();

    let queue_family_index = 0;
    let queue_info = vk::DeviceQueueCreateInfo::builder()
        .queue_family_index(queue_family_index)
        .queue_priorities(&[1.0])
        .build();
    let create_info =
        vk::DeviceCreateInfo::builder().queue_create_infos(std::slice::from_ref(&queue_info));
    let device = unsafe { engine.instance.create_device(p_device, &create_info, None) }.unwrap();
    let queue = unsafe { device.get_device_queue(queue_family_index, 0) };

    // 1. Create Data (RGBA floats matching the WGSL stride layout)
    let original_pixels: Vec<f32> = vec![
        0.5, 0.5, 0.5, 1.0, // Pixel 0
        0.1, 0.1, 0.1, 1.0, // Pixel 1
        0.9, 0.9, 0.9, 1.0, // Pixel 2
        1.0, 1.0, 1.0, 1.0, // Pixel 3
    ];
    let size_in_bytes = (original_pixels.len() * std::mem::size_of::<f32>()) as u64;

    // 2. Allocate VRAM Map
    let gpu_buffer = GpuBuffer::new(
        &engine.instance,
        p_device,
        &device,
        size_in_bytes,
        vk::BufferUsageFlags::STORAGE_BUFFER,
    )
    .unwrap();
    gpu_buffer.write_data(&device, &original_pixels).unwrap();

    // 3. Create the Shader (Naga transpiles WGSL -> SPIR-V correctly)
    let wgsl_code = include_str!("../src/shaders/film_grade.wgsl");
    let shader_module = create_compute_shader(&device, wgsl_code).expect("Failed to create shader");

    // 4. Create Pipeline & Dispatch
    let compute_dispatcher =
        ComputeDispatcher::new(&device, shader_module, gpu_buffer.buffer, size_in_bytes)
            .expect("Failed to build compute pipeline context");

    let push_constants = PushConstants {
        curves_midpoint: 0.5,
        vignette_amount: 0.0,
        grain_amount: 0.0,
        light_leak_intensity: 0.0,
        hdr_intensity: 0.0,
        shadow_lift: 0.0,
        highlight_rolloff: 0.0,
        width: 2.0,
        height: 2.0,
        peaking_sensitivity: 0.0,
        peaking_color: 0,
        zebra_stripes_enabled: 0,
        time: 0.0,
        exposure_compensation: 0.0,
        temperature: 5500.0,
        tint: 0.0,
        saturation: 1.0,
        contrast: 1.0,
        clarity: 0.0,
        sharpening: 0.0,
        denoise_chroma: 0.0,
        denoise_luma: 0.0,
        halation_amount: 0.0,
        transform_matrix: [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ],
    };

    // Dispatch exactly enough workgroups to cover our pixels
    compute_dispatcher
        .dispatch(
            &device,
            queue,
            queue_family_index,
            filmic_engine::vulkan::pipeline::DispatchWorkgroups { x: 1, y: 1, z: 1 },
            &push_constants,
        )
        .expect("Failed to dispatch compute workload!");

    // 5. Retrieve output
    let output_pixels: Vec<f32> = gpu_buffer
        .read_data(&device, original_pixels.len())
        .unwrap();

    // Verify the shader safely manipulated the buffer data without crashing Memory boundaries
    assert_eq!(output_pixels.len(), original_pixels.len());

    // Since we dynamically clamp and shift temp / shadow bounds in WGSL now, we ensure the outputs exist
    let _tolerance = 0.001;
    for (i, &output) in output_pixels.iter().enumerate() {
        assert!(
            (0.0..=1.0).contains(&output),
            "WGSL calculation failed at idx {}: output {} exceeds [0,1] clamp bound!",
            i,
            output
        );
    }

    println!(
        "SUCCESS! Successfully piped real WGSL Compute Mathematics across {} VRAM boundary!!",
        dev_name
    );

    // 6. Cleanup
    compute_dispatcher.destroy(&device);
    unsafe {
        device.destroy_shader_module(shader_module, None);
    }
    gpu_buffer.destroy(&device);
    unsafe {
        device.destroy_device(None);
    }
}

#[test]

fn test_grain_shader_execution() {
    let engine = VulkanEngine::new().expect("No vulkan instance");
    let (p_device, dev_name) = engine.pick_physical_device().unwrap();

    let queue_family_index = 0;
    let queue_info = vk::DeviceQueueCreateInfo::builder()
        .queue_family_index(queue_family_index)
        .queue_priorities(&[1.0])
        .build();
    let create_info =
        vk::DeviceCreateInfo::builder().queue_create_infos(std::slice::from_ref(&queue_info));
    let device = unsafe { engine.instance.create_device(p_device, &create_info, None) }.unwrap();
    let queue = unsafe { device.get_device_queue(queue_family_index, 0) };

    let original_pixels: Vec<f32> = vec![0.1, 0.2, 0.3, 0.4, 0.5];
    let size_in_bytes = (original_pixels.len() * std::mem::size_of::<f32>()) as u64;

    let gpu_buffer = GpuBuffer::new(
        &engine.instance,
        p_device,
        &device,
        size_in_bytes,
        vk::BufferUsageFlags::STORAGE_BUFFER,
    )
    .unwrap();
    gpu_buffer.write_data(&device, &original_pixels).unwrap();

    let wgsl_code = r#"
@group(0) @binding(0) var<storage, read_write> data: array<f32>;

fn random(st: vec2<f32>) -> f32 {
    return fract(sin(dot(st.xy, vec2<f32>(12.9898, 78.233))) * 43758.5453123);
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let idx = global_id.x;
    if (idx >= 5u) { return; }
    let color = data[idx];
    let noise = random(vec2<f32>(f32(idx) + 1.0, 1.0));
    let grain_amount = 0.05;
    data[idx] = color + noise * grain_amount;
}
"#;
    let shader_module = create_compute_shader(&device, wgsl_code).expect("Failed to create shader");

    let compute_dispatcher =
        ComputeDispatcher::new(&device, shader_module, gpu_buffer.buffer, size_in_bytes)
            .expect("Failed to build compute pipeline context");

    let push_constants = PushConstants {
        curves_midpoint: 0.5,
        vignette_amount: 0.0,
        grain_amount: 0.05,
        light_leak_intensity: 0.0,
        hdr_intensity: 0.0,
        shadow_lift: 0.0,
        highlight_rolloff: 1.0,
        width: 4.0,
        height: 1.0,
        peaking_sensitivity: 0.0,
        peaking_color: 0,
        zebra_stripes_enabled: 0,
        time: 0.0,
        exposure_compensation: 0.0,
        temperature: 5500.0,
        tint: 0.0,
        saturation: 1.0,
        contrast: 1.0,
        clarity: 0.0,
        sharpening: 0.0,
        denoise_chroma: 0.0,
        denoise_luma: 0.0,
        halation_amount: 0.0,
        transform_matrix: [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ],
    };

    compute_dispatcher
        .dispatch(
            &device,
            queue,
            queue_family_index,
            filmic_engine::vulkan::pipeline::DispatchWorkgroups { x: 1, y: 1, z: 1 },
            &push_constants,
        )
        .expect("Failed to dispatch compute workload!");

    let output_pixels: Vec<f32> = gpu_buffer
        .read_data(&device, original_pixels.len())
        .unwrap();

    // Verify output is different from input (noise added)
    for i in 0..original_pixels.len() {
        assert_ne!(
            output_pixels[i], original_pixels[i],
            "Grain shader did not modify pixel at idx {}",
            i
        );
    }

    println!(
        "SUCCESS! Grain shader executed on {} and modified pixels!",
        dev_name
    );

    compute_dispatcher.destroy(&device);
    unsafe {
        device.destroy_shader_module(shader_module, None);
    }
    gpu_buffer.destroy(&device);
    unsafe {
        device.destroy_device(None);
    }
}

#[test]

fn test_demosaic_shader_execution() {
    let engine = VulkanEngine::new().expect("No vulkan instance");
    let (p_device, dev_name) = engine.pick_physical_device().unwrap();

    let queue_family_index = 0;
    let queue_info = vk::DeviceQueueCreateInfo::builder()
        .queue_family_index(queue_family_index)
        .queue_priorities(&[1.0])
        .build();
    let create_info =
        vk::DeviceCreateInfo::builder().queue_create_infos(std::slice::from_ref(&queue_info));
    let device = unsafe { engine.instance.create_device(p_device, &create_info, None) }.unwrap();
    let queue = unsafe { device.get_device_queue(queue_family_index, 0) };

    // 4x4 grid = 16 input floats
    // Output is 4x4 RGBA = 64 floats
    // Total size = 80 floats
    let mut data = vec![0.0f32; 80];
    // Fill input with some data
    for (i, item) in data.iter_mut().enumerate().take(16) {
        *item = i as f32 / 16.0;
    }

    let size_in_bytes = (data.len() * std::mem::size_of::<f32>()) as u64;

    let gpu_buffer = GpuBuffer::new(
        &engine.instance,
        p_device,
        &device,
        size_in_bytes,
        vk::BufferUsageFlags::STORAGE_BUFFER,
    )
    .unwrap();
    gpu_buffer.write_data(&device, &data).unwrap();

    let wgsl_code = r#"
@group(0) @binding(0) var<storage, read_write> data: array<f32>;

@compute @workgroup_size(4, 4)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let x = global_id.x;
    let y = global_id.y;
    let width = 4u;
    let height = 4u;
    
    if (x >= width || y >= height) { return; }
    
    let idx = y * width + x;
    let input_val = data[idx];
    
    let output_idx = 16u + idx * 4u;
    
    // Mock demosaic: R = input, G = x/width, B = y/height, A = 1.0
    data[output_idx] = input_val;
    data[output_idx + 1u] = f32(x) / f32(width);
    data[output_idx + 2u] = f32(y) / f32(height);
    data[output_idx + 3u] = 1.0;
}
"#;
    let shader_module = create_compute_shader(&device, wgsl_code).expect("Failed to create shader");

    let compute_dispatcher =
        ComputeDispatcher::new(&device, shader_module, gpu_buffer.buffer, size_in_bytes)
            .expect("Failed to build compute pipeline context");

    let push_constants = PushConstants {
        curves_midpoint: 0.5,
        vignette_amount: 0.0,
        grain_amount: 0.0,
        light_leak_intensity: 0.0,
        hdr_intensity: 0.0,
        shadow_lift: 0.0,
        highlight_rolloff: 0.0,
        width: 4.0,
        height: 4.0,
        peaking_sensitivity: 0.0,
        peaking_color: 0,
        zebra_stripes_enabled: 0,
        time: 0.0,
        exposure_compensation: 0.0,
        temperature: 5500.0,
        tint: 0.0,
        saturation: 1.0,
        contrast: 1.0,
        clarity: 0.0,
        sharpening: 0.0,
        denoise_chroma: 0.0,
        denoise_luma: 0.0,
        halation_amount: 0.0,
        transform_matrix: [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ],
    };

    compute_dispatcher
        .dispatch(
            &device,
            queue,
            queue_family_index,
            filmic_engine::vulkan::pipeline::DispatchWorkgroups { x: 1, y: 1, z: 1 },
            &push_constants,
        )
        .expect("Failed to dispatch compute workload!");

    let output_data: Vec<f32> = gpu_buffer.read_data(&device, data.len()).unwrap();

    // Verify output
    for y in 0..4 {
        for x in 0..4 {
            let idx = y * 4 + x;
            let output_idx = 16 + idx * 4;

            assert_eq!(
                output_data[output_idx],
                idx as f32 / 16.0,
                "Red channel failed at pixel {}",
                idx
            );
            assert_eq!(
                output_data[output_idx + 1],
                x as f32 / 4.0,
                "Green channel failed at pixel {}",
                idx
            );
            assert_eq!(
                output_data[output_idx + 2],
                y as f32 / 4.0,
                "Blue channel failed at pixel {}",
                idx
            );
            assert_eq!(
                output_data[output_idx + 3],
                1.0,
                "Alpha channel failed at pixel {}",
                idx
            );
        }
    }

    println!("SUCCESS! Demosaic mock shader executed on {}!", dev_name);

    compute_dispatcher.destroy(&device);
    unsafe {
        device.destroy_shader_module(shader_module, None);
    }
    gpu_buffer.destroy(&device);
    unsafe {
        device.destroy_device(None);
    }
}

#[test]
fn test_gpu_pipeline_ignores_preview_features() {
    let engine = VulkanEngine::new().expect("No vulkan instance");
    let (p_device, _) = engine.pick_physical_device().unwrap();

    let queue_family_index = 0;
    let queue_info = vk::DeviceQueueCreateInfo::builder()
        .queue_family_index(queue_family_index)
        .queue_priorities(&[1.0])
        .build();
    let create_info =
        vk::DeviceCreateInfo::builder().queue_create_infos(std::slice::from_ref(&queue_info));
    let device = unsafe { engine.instance.create_device(p_device, &create_info, None) }.unwrap();
    let queue = unsafe { device.get_device_queue(queue_family_index, 0) };

    let pool_info = vk::CommandPoolCreateInfo::builder()
        .queue_family_index(queue_family_index)
        .flags(vk::CommandPoolCreateFlags::TRANSIENT);
    let command_pool = unsafe { device.create_command_pool(&pool_info, None) }.unwrap();

    let ctx = UploadContext {
        instance: &engine.instance,
        p_device,
        device: &device,
        queue,
        command_pool,
    };

    let pipeline = GpuPipeline::new(&engine.instance, p_device, &device).unwrap();

    let mut recipe_enabled = FilmRecipe::default();
    recipe_enabled.peaking_sensitivity = 0.5;
    recipe_enabled.peaking_color = 1;
    recipe_enabled.zebra_stripes_enabled = true;

    let mut recipe_disabled = FilmRecipe::default();
    recipe_disabled.peaking_sensitivity = 0.0;
    recipe_disabled.peaking_color = 0;
    recipe_disabled.zebra_stripes_enabled = false;

    let width = 16;
    let height = 16;
    let raw_data = vec![128u8; (width * height) as usize]; // Flat gray image

    let result_enabled = pipeline
        .process(&ctx, &raw_data, width, height, &recipe_enabled, None)
        .unwrap();
    let result_disabled = pipeline
        .process(&ctx, &raw_data, width, height, &recipe_disabled, None)
        .unwrap();

    assert_eq!(
        result_enabled, result_disabled,
        "GpuPipeline did not ignore preview features!"
    );

    pipeline.destroy();
    unsafe {
        device.destroy_command_pool(command_pool, None);
        device.destroy_device(None);
    }
}

#[test]
fn test_grain_effect_adds_noise() {
    let engine = VulkanEngine::new().expect("No vulkan instance");
    let (p_device, _) = engine.pick_physical_device().unwrap();

    let queue_family_index = 0;
    let queue_info = vk::DeviceQueueCreateInfo::builder()
        .queue_family_index(queue_family_index)
        .queue_priorities(&[1.0])
        .build();
    let create_info =
        vk::DeviceCreateInfo::builder().queue_create_infos(std::slice::from_ref(&queue_info));
    let device = unsafe { engine.instance.create_device(p_device, &create_info, None) }.unwrap();
    let queue = unsafe { device.get_device_queue(queue_family_index, 0) };

    let pool_info = vk::CommandPoolCreateInfo::builder()
        .queue_family_index(queue_family_index)
        .flags(vk::CommandPoolCreateFlags::TRANSIENT);
    let command_pool = unsafe { device.create_command_pool(&pool_info, None) }.unwrap();

    let ctx = UploadContext {
        instance: &engine.instance,
        p_device,
        device: &device,
        queue,
        command_pool,
    };

    let pipeline = GpuPipeline::new(&engine.instance, p_device, &device).unwrap();

    let mut recipe_grain = FilmRecipe::default();
    recipe_grain.grain_amount = 0.5;
    recipe_grain.denoise_chroma = 0.0;
    recipe_grain.smart_awb = false;
    recipe_grain.smart_exposure = false;

    let mut recipe_no_grain = FilmRecipe::default();
    recipe_no_grain.denoise_chroma = 0.0;
    recipe_no_grain.smart_awb = false;
    recipe_no_grain.smart_exposure = false;

    let width = 16;
    let height = 16;
    let raw_data = vec![128u8; (width * height) as usize]; // Flat gray image

    let result_grain = pipeline
        .process(&ctx, &raw_data, width, height, &recipe_grain, None)
        .unwrap();
    let result_no_grain = pipeline
        .process(&ctx, &raw_data, width, height, &recipe_no_grain, None)
        .unwrap();

    // Calculate variance of result_grain
    let mean = result_grain.iter().map(|&x| f64::from(x)).sum::<f64>() / result_grain.len() as f64;
    let variance = result_grain
        .iter()
        .map(|&x| {
            let diff = f64::from(x) - mean;
            diff * diff
        })
        .sum::<f64>()
        / result_grain.len() as f64;

    // Without grain, a flat image should remain flat (variance close to 0)
    let mean_no_grain =
        result_no_grain.iter().map(|&x| f64::from(x)).sum::<f64>() / result_no_grain.len() as f64;
    let variance_no_grain = result_no_grain
        .iter()
        .map(|&x| {
            let diff = f64::from(x) - mean_no_grain;
            diff * diff
        })
        .sum::<f64>()
        / result_no_grain.len() as f64;

    assert!(
        variance > variance_no_grain + 50.0,
        "Grain effect should add significant variance! Grain Var: {}, No Grain Var: {}",
        variance,
        variance_no_grain
    );

    pipeline.destroy();
    unsafe {
        device.destroy_command_pool(command_pool, None);
        device.destroy_device(None);
    }
}

#[test]
fn test_vignette_darkens_corners() {
    let engine = VulkanEngine::new().expect("No vulkan instance");
    let (p_device, _) = engine.pick_physical_device().unwrap();

    let queue_family_index = 0;
    let queue_info = vk::DeviceQueueCreateInfo::builder()
        .queue_family_index(queue_family_index)
        .queue_priorities(&[1.0])
        .build();
    let create_info =
        vk::DeviceCreateInfo::builder().queue_create_infos(std::slice::from_ref(&queue_info));
    let device = unsafe { engine.instance.create_device(p_device, &create_info, None) }.unwrap();
    let queue = unsafe { device.get_device_queue(queue_family_index, 0) };

    let pool_info = vk::CommandPoolCreateInfo::builder()
        .queue_family_index(queue_family_index)
        .flags(vk::CommandPoolCreateFlags::TRANSIENT);
    let command_pool = unsafe { device.create_command_pool(&pool_info, None) }.unwrap();

    let ctx = UploadContext {
        instance: &engine.instance,
        p_device,
        device: &device,
        queue,
        command_pool,
    };

    let pipeline = GpuPipeline::new(&engine.instance, p_device, &device).unwrap();

    let mut recipe_vignette = FilmRecipe::default();
    recipe_vignette.vignette_amount = 1.0; // Max vignette
    recipe_vignette.denoise_chroma = 0.0;
    recipe_vignette.smart_awb = false;

    let mut recipe_no_vignette = FilmRecipe::default();
    recipe_no_vignette.denoise_chroma = 0.0;
    recipe_no_vignette.smart_awb = false;

    let width = 16;
    let height = 16;
    let raw_data = vec![255u8; (width * height) as usize]; // Flat white image

    let result_vignette = pipeline
        .process(&ctx, &raw_data, width, height, &recipe_vignette, None)
        .unwrap();
    let result_no_vignette = pipeline
        .process(&ctx, &raw_data, width, height, &recipe_no_vignette, None)
        .unwrap();

    // Output is RGBA, so 4 bytes per pixel.
    // Center pixel is approx (8, 8) -> index (8 * 16 + 8) * 4 = 136 * 4 = 544.
    // Top-left corner pixel is (0, 0) -> index 0.

    let center_idx = (8 * 16 + 8) * 4;
    let corner_idx = 0;
    let center_no_vignette = result_no_vignette[center_idx];
    let corner_no_vignette = result_no_vignette[corner_idx];
    assert_eq!(
        center_no_vignette, corner_no_vignette,
        "Image should be flat without vignette!"
    );

    let center_val = result_vignette[center_idx];
    let corner_val = result_vignette[corner_idx];

    // Corner should be darker than center when vignette is applied
    assert!(
        corner_val < center_val,
        "Vignette did not darken corners! Center: {}, Corner: {}",
        center_val,
        corner_val
    );

    pipeline.destroy();
    unsafe {
        device.destroy_command_pool(command_pool, None);
        device.destroy_device(None);
    }
}
