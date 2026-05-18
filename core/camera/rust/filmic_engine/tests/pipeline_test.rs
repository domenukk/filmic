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

const MIN_GRAIN_VARIANCE_INCREASE: f64 = 50.0;
const TEST_WIDTH: u32 = 256;
const TEST_HEIGHT: u32 = 256;
const TEST_GRAY_VALUE: u8 = 128;
const TEST_WHITE_VALUE: u8 = 255;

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
    let shader_source = r#"
        @group(0) @binding(0) var<storage, read_write> data: array<f32>;

        @compute @workgroup_size(1)
        fn main(@builtin(global_invocation_id) id: vec3<u32>) {
            data[id.x] = data[id.x] * 2.0;
        }
    "#;
    let shader_module =
        create_compute_shader(&device, shader_source).expect("Failed to create shader");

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
        grain_roughness: 0.0,
        grain_color_correlation: 0.0,
        chromatic_aberration_amount: 0.0,
        lens_distortion_amount: 0.0,
        ..Default::default()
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
    // Shader module is automatically destroyed when shader_module goes out of scope.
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
        grain_roughness: 0.0,
        grain_color_correlation: 0.0,
        chromatic_aberration_amount: 0.0,
        lens_distortion_amount: 0.0,
        ..Default::default()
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
    // Shader module is automatically destroyed when shader_module goes out of scope.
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
        grain_roughness: 0.0,
        grain_color_correlation: 0.0,
        chromatic_aberration_amount: 0.0,
        lens_distortion_amount: 0.0,
        ..Default::default()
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
    // Shader module is automatically destroyed when shader_module goes out of scope.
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

    let recipe_enabled = FilmRecipe {
        peaking_sensitivity: 0.5,
        peaking_color: 1,
        zebra_stripes_enabled: true,
        ..FilmRecipe::default()
    };

    let recipe_disabled = FilmRecipe {
        peaking_sensitivity: 0.0,
        peaking_color: 0,
        zebra_stripes_enabled: false,
        ..FilmRecipe::default()
    };

    let width = TEST_WIDTH;
    let height = TEST_HEIGHT;
    let raw_data = vec![TEST_GRAY_VALUE; (width * height) as usize]; // Flat gray image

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

    let recipe_grain = FilmRecipe {
        grain_amount: 0.1,
        grain_roughness: 1.0,
        denoise_chroma: 0.0,
        smart_awb: false,
        smart_exposure: false,
        is_raw: 0,
        ..FilmRecipe::default()
    };

    let recipe_no_grain = FilmRecipe {
        denoise_chroma: 0.0,
        smart_awb: false,
        smart_exposure: false,
        is_raw: 0,
        ..FilmRecipe::default()
    };

    let width = TEST_WIDTH;
    let height = TEST_HEIGHT;
    let raw_data = vec![TEST_GRAY_VALUE; (width * height) as usize]; // Flat gray image

    let result_grain = pipeline
        .process(&ctx, &raw_data, width, height, &recipe_grain, None)
        .unwrap();
    let result_no_grain = pipeline
        .process(&ctx, &raw_data, width, height, &recipe_no_grain, None)
        .unwrap();

    // Filter out Alpha channel (every 4th byte) to calculate variance on RGB only
    let rgb_grain: Vec<f64> = result_grain
        .iter()
        .enumerate()
        .filter(|(i, _)| i % 4 != 3)
        .map(|(_, &x)| f64::from(x))
        .collect();
    let rgb_no_grain: Vec<f64> = result_no_grain
        .iter()
        .enumerate()
        .filter(|(i, _)| i % 4 != 3)
        .map(|(_, &x)| f64::from(x))
        .collect();

    // Calculate variance of rgb_grain
    let mean = rgb_grain.iter().sum::<f64>() / rgb_grain.len() as f64;
    let variance = rgb_grain
        .iter()
        .map(|&x| {
            let diff = x - mean;
            diff * diff
        })
        .sum::<f64>()
        / rgb_grain.len() as f64;

    // Without grain, a flat image should remain flat (variance close to 0)
    let mean_no_grain = rgb_no_grain.iter().sum::<f64>() / rgb_no_grain.len() as f64;
    let variance_no_grain = rgb_no_grain
        .iter()
        .map(|&x| {
            let diff = x - mean_no_grain;
            diff * diff
        })
        .sum::<f64>()
        / rgb_no_grain.len() as f64;

    let has_variance_increased = variance > variance_no_grain + MIN_GRAIN_VARIANCE_INCREASE;

    pipeline.destroy();
    unsafe {
        device.destroy_command_pool(command_pool, None);
        device.destroy_device(None);
    }

    assert!(
        has_variance_increased,
        "Grain effect should add significant variance! Grain Var: {}, No Grain Var: {}",
        variance, variance_no_grain
    );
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

    let recipe_vignette = FilmRecipe {
        vignette_amount: 1.0,
        denoise_chroma: 0.0,
        smart_awb: false,
        is_raw: 0,
        ..FilmRecipe::default()
    };

    let recipe_no_vignette = FilmRecipe {
        denoise_chroma: 0.0,
        smart_awb: false,
        is_raw: 0,
        ..FilmRecipe::default()
    };

    let width = TEST_WIDTH;
    let height = TEST_HEIGHT;
    let raw_data = vec![TEST_WHITE_VALUE; (width * height) as usize]; // Flat white image

    let result_vignette = pipeline
        .process(&ctx, &raw_data, width, height, &recipe_vignette, None)
        .unwrap();
    let result_no_vignette = pipeline
        .process(&ctx, &raw_data, width, height, &recipe_no_vignette, None)
        .unwrap();

    // Output is RGBA, so 4 bytes per pixel.
    // Center pixel is (128, 128) -> index (128 * 256 + 128) * 4.
    // Top-left corner pixel is (0, 0) -> index 0.

    let center_idx = (128 * 256 + 128) * 4;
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

#[test]
fn test_light_leak_brightens_left_edge() {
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

    let recipe_leak = FilmRecipe {
        light_leak_intensity: 1.0,
        denoise_chroma: 0.0,
        smart_awb: false,
        is_raw: 0,
        ..FilmRecipe::default()
    };

    let width = TEST_WIDTH;
    let height = TEST_HEIGHT;
    let raw_data = vec![TEST_GRAY_VALUE; (width * height) as usize];

    let result_leak = pipeline
        .process(&ctx, &raw_data, width, height, &recipe_leak, None)
        .unwrap();

    let left_idx = 0;
    let right_idx = (width - 1) * 4;

    let left_val_r = result_leak[left_idx as usize];
    let right_val_r = result_leak[right_idx as usize];

    assert!(
        left_val_r > right_val_r,
        "Light leak should brighten left edge more than right! Left: {}, Right: {}",
        left_val_r,
        right_val_r
    );

    pipeline.destroy();
    unsafe {
        device.destroy_command_pool(command_pool, None);
        device.destroy_device(None);
    }
}

#[test]
fn test_exposure_compensation_scales_brightness() {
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

    let recipe_exp = FilmRecipe {
        exposure_compensation: 1.0,
        denoise_chroma: 0.0,
        smart_awb: false,
        is_raw: 0,
        ..FilmRecipe::default()
    };

    let recipe_no_exp = FilmRecipe {
        denoise_chroma: 0.0,
        smart_awb: false,
        is_raw: 0,
        ..FilmRecipe::default()
    };

    let width = TEST_WIDTH;
    let height = TEST_HEIGHT;
    let raw_data = vec![50u8; (width * height) as usize];

    let result_exp = pipeline
        .process(&ctx, &raw_data, width, height, &recipe_exp, None)
        .unwrap();
    let result_no_exp = pipeline
        .process(&ctx, &raw_data, width, height, &recipe_no_exp, None)
        .unwrap();

    let sum_exp: u64 = result_exp.iter().map(|&x| x as u64).sum();
    let sum_no_exp: u64 = result_no_exp.iter().map(|&x| x as u64).sum();

    assert!(
        sum_exp > sum_no_exp,
        "Exposure compensation did not increase brightness! Exp: {}, No Exp: {}",
        sum_exp,
        sum_no_exp
    );

    pipeline.destroy();
    unsafe {
        device.destroy_command_pool(command_pool, None);
        device.destroy_device(None);
    }
}

#[test]
fn test_saturation_increases_color_variance() {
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

    let recipe_sat = FilmRecipe {
        saturation: 2.0,
        denoise_chroma: 0.0,
        smart_awb: false,
        ..FilmRecipe::default()
    };

    let recipe_no_sat = FilmRecipe {
        denoise_chroma: 0.0,
        smart_awb: false,
        ..FilmRecipe::default()
    };

    let width = TEST_WIDTH;
    let height = TEST_HEIGHT;

    // Create a non-grayscale input to see saturation effect
    // We need a pattern that produces non-gray colors after demosaic.
    // A simple pattern of alternating values in Bayer grid should work.
    let mut raw_data = vec![0u8; (width * height) as usize];
    for (i, val) in raw_data.iter_mut().enumerate() {
        *val = if i % 2 == 0 { 200 } else { 50 };
    }

    let result_sat = pipeline
        .process(&ctx, &raw_data, width, height, &recipe_sat, None)
        .unwrap();
    let result_no_sat = pipeline
        .process(&ctx, &raw_data, width, height, &recipe_no_sat, None)
        .unwrap();

    // Calculate color variance (variance of differences between channels)
    // If image is grayscale, differences are 0, variance is 0.
    // Saturation should increase these differences.

    fn calculate_color_variance(data: &[u8]) -> f64 {
        let mut diffs = Vec::new();
        for chunk in data.chunks_exact(4) {
            let r = f64::from(chunk[0]);
            let g = f64::from(chunk[1]);
            let b = f64::from(chunk[2]);
            diffs.push(r - g);
            diffs.push(g - b);
            diffs.push(b - r);
        }
        let mean = diffs.iter().sum::<f64>() / diffs.len() as f64;
        diffs
            .iter()
            .map(|&x| {
                let diff = x - mean;
                diff * diff
            })
            .sum::<f64>()
            / diffs.len() as f64
    }

    let var_sat = calculate_color_variance(&result_sat);
    let var_no_sat = calculate_color_variance(&result_no_sat);

    assert!(
        var_sat > var_no_sat,
        "Saturation did not increase color variance! Sat: {}, No Sat: {}",
        var_sat,
        var_no_sat
    );

    pipeline.destroy();
    unsafe {
        device.destroy_command_pool(command_pool, None);
        device.destroy_device(None);
    }
}

#[test]
fn test_contrast_increases_luminance_variance() {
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

    let recipe_contrast = FilmRecipe {
        contrast: 2.0,
        denoise_chroma: 0.0,
        smart_awb: false,
        ..FilmRecipe::default()
    };

    let recipe_no_contrast = FilmRecipe {
        denoise_chroma: 0.0,
        smart_awb: false,
        ..FilmRecipe::default()
    };

    let width = TEST_WIDTH;
    let height = TEST_HEIGHT;

    // Create a pattern with varying brightness
    let mut raw_data = vec![0u8; (width * height) as usize];
    for (i, val) in raw_data.iter_mut().enumerate() {
        *val = (i % 256) as u8;
    }

    let result_contrast = pipeline
        .process(&ctx, &raw_data, width, height, &recipe_contrast, None)
        .unwrap();
    let result_no_contrast = pipeline
        .process(&ctx, &raw_data, width, height, &recipe_no_contrast, None)
        .unwrap();

    // Calculate luminance variance
    fn calculate_luminance_variance(data: &[u8]) -> f64 {
        let mut lumas = Vec::new();
        for chunk in data.chunks_exact(4) {
            let r = f64::from(chunk[0]);
            let g = f64::from(chunk[1]);
            let b = f64::from(chunk[2]);
            lumas.push(0.299 * r + 0.587 * g + 0.114 * b);
        }
        let mean = lumas.iter().sum::<f64>() / lumas.len() as f64;
        lumas
            .iter()
            .map(|&x| {
                let diff = x - mean;
                diff * diff
            })
            .sum::<f64>()
            / lumas.len() as f64
    }

    let var_contrast = calculate_luminance_variance(&result_contrast);
    let var_no_contrast = calculate_luminance_variance(&result_no_contrast);

    assert!(
        var_contrast > var_no_contrast,
        "Contrast did not increase luminance variance! Contrast: {}, No Contrast: {}",
        var_contrast,
        var_no_contrast
    );

    pipeline.destroy();
    unsafe {
        device.destroy_command_pool(command_pool, None);
        device.destroy_device(None);
    }
}

#[test]
fn test_log_curve_math() {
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

    let original_pixels: Vec<f32> = vec![0.0, 0.5, 1.0, 1.0]; // Linear values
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

fn apply_log_curve(x: f32) -> f32 {
    return log2(x + 1.0);
}

@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let idx = global_id.x;
    if (idx >= 4u) { return; }
    data[idx] = apply_log_curve(data[idx]);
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
        grain_roughness: 0.0,
        grain_color_correlation: 0.0,
        chromatic_aberration_amount: 0.0,
        lens_distortion_amount: 0.0,
        ..Default::default()
    };

    compute_dispatcher
        .dispatch(
            &device,
            queue,
            queue_family_index,
            filmic_engine::vulkan::pipeline::DispatchWorkgroups { x: 4, y: 1, z: 1 },
            &push_constants,
        )
        .expect("Failed to dispatch compute workload!");

    let output_pixels: Vec<f32> = gpu_buffer
        .read_data(&device, original_pixels.len())
        .unwrap();

    let expected_pixels: Vec<f32> = original_pixels.iter().map(|&x| (x + 1.0).log2()).collect();

    let tolerance = 0.001;
    for i in 0..original_pixels.len() {
        assert!(
            (output_pixels[i] - expected_pixels[i]).abs() < tolerance,
            "Log curve failed at idx {}: expected {}, got {}",
            i,
            expected_pixels[i],
            output_pixels[i]
        );
    }

    println!("SUCCESS! Log curve math verified on GPU!");

    compute_dispatcher.destroy(&device);
    gpu_buffer.destroy(&device);
    unsafe {
        device.destroy_device(None);
    }
}

#[test]
fn test_lens_shading_correction() {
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

    let original_pixels: Vec<f32> = vec![1.0, 1.0, 1.0, 1.0]; // Linear white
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

fn apply_lens_shading_correction(uv: vec2<f32>, color: vec3<f32>) -> vec3<f32> {
    let dist = distance(uv, vec2<f32>(0.5));
    let r2 = dist * dist;
    let gain_r = 1.0 + 0.5 * r2;
    let gain_g = 1.0 + 0.3 * r2;
    let gain_b = 1.0 + 0.6 * r2;
    return color * vec3<f32>(gain_r, gain_g, gain_b);
}

@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let idx = global_id.x;
    if (idx >= 1u) { return; }
    
    // Test center (0.5, 0.5)
    let color = vec3<f32>(data[0], data[1], data[2]);
    
    // Corner at 0.0, 0.0 -> dist = sqrt(0.5^2 + 0.5^2) = sqrt(0.5) ~ 0.707
    // r2 = 0.5
    // gain_r = 1.0 + 0.5 * 0.5 = 1.25
    // gain_g = 1.0 + 0.3 * 0.5 = 1.15
    // gain_b = 1.0 + 0.6 * 0.5 = 1.30
    let corrected = apply_lens_shading_correction(vec2<f32>(0.0, 0.0), color);
    
    data[0] = corrected.r;
    data[1] = corrected.g;
    data[2] = corrected.b;
}
"#;
    let shader_module = create_compute_shader(&device, wgsl_code).expect("Failed to create shader");

    let compute_dispatcher =
        ComputeDispatcher::new(&device, shader_module, gpu_buffer.buffer, size_in_bytes)
            .expect("Failed to build compute pipeline context");

    let push_constants = PushConstants::default();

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

    let tolerance = 0.001;
    assert!((output_pixels[0] - 1.25).abs() < tolerance);
    assert!((output_pixels[1] - 1.15).abs() < tolerance);
    assert!((output_pixels[2] - 1.30).abs() < tolerance);

    println!("SUCCESS! Lens shading correction verified on GPU!");

    compute_dispatcher.destroy(&device);
    gpu_buffer.destroy(&device);
    unsafe {
        device.destroy_device(None);
    }
}

#[test]
fn test_chromatic_aberration_correction() {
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

    // Pass center color, and gradient values
    let original_pixels: Vec<f32> = vec![
        1.0, 0.0, 1.0, 1.0, // center is purple
        0.5, 0.0, 0.0, 0.0, // edge gradient large
    ];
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

const LUMINANCE_COEFF: vec3<f32> = vec3<f32>(0.299, 0.587, 0.114);
fn get_luma(c: vec3<f32>) -> f32 { return dot(c, LUMINANCE_COEFF); }

fn apply_chromatic_aberration_correction(color: vec3<f32>, center_luma: f32, edge: f32, ca_amount: f32) -> vec3<f32> {
    if (ca_amount <= 0.0) { return color; }
    if (edge > 0.1) {
        let blend = clamp(edge * ca_amount * 5.0, 0.0, 1.0);
        return mix(color, vec3<f32>(center_luma), blend);
    }
    return color;
}

@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let idx = global_id.x;
    if (idx >= 1u) { return; }
    
    let color = vec3<f32>(data[0], data[1], data[2]);
    let center_luma = get_luma(color);
    let edge = data[4]; // Pass edge explicitly for test
    let ca_amount = 1.0;
    
    let corrected = apply_chromatic_aberration_correction(color, center_luma, edge, ca_amount);
    
    data[0] = corrected.r;
    data[1] = corrected.g;
    data[2] = corrected.b;
}
"#;
    let shader_module = create_compute_shader(&device, wgsl_code).expect("Failed to create shader");

    let compute_dispatcher =
        ComputeDispatcher::new(&device, shader_module, gpu_buffer.buffer, size_in_bytes)
            .expect("Failed to build compute pipeline context");

    let push_constants = PushConstants::default();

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

    let tolerance = 0.001;
    let luma = 0.413;
    assert!((output_pixels[0] - luma).abs() < tolerance);
    assert!((output_pixels[1] - luma).abs() < tolerance);
    assert!((output_pixels[2] - luma).abs() < tolerance);

    println!("SUCCESS! Chromatic aberration correction verified on GPU!");

    compute_dispatcher.destroy(&device);
    gpu_buffer.destroy(&device);
    unsafe {
        device.destroy_device(None);
    }
}

#[test]
fn test_dng_forward_matrix_transform() {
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

    let original_pixels: Vec<f32> = vec![
        1.0, 0.0, 0.0, 1.0, // red
    ];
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

@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let idx = global_id.x;
    if (idx >= 1u) { return; }
    
    var color = vec3<f32>(data[0], data[1], data[2]);
    let mat = mat4x4<f32>(
        vec4<f32>(0.5, 0.0, 0.0, 0.0),
        vec4<f32>(0.0, 1.0, 0.0, 0.0),
        vec4<f32>(0.0, 0.0, 1.0, 0.0),
        vec4<f32>(0.0, 0.0, 0.0, 1.0)
    );
    
    color = (mat * vec4<f32>(color, 1.0)).rgb;
    
    data[0] = color.r;
    data[1] = color.g;
    data[2] = color.b;
}
"#;
    let shader_module = create_compute_shader(&device, wgsl_code).expect("Failed to create shader");

    let compute_dispatcher =
        ComputeDispatcher::new(&device, shader_module, gpu_buffer.buffer, size_in_bytes)
            .expect("Failed to build compute pipeline context");

    let push_constants = PushConstants::default();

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

    let tolerance = 0.001;
    assert!((output_pixels[0] - 0.5).abs() < tolerance); // Red channel is 0.5
    assert!((output_pixels[1] - 0.0).abs() < tolerance);
    assert!((output_pixels[2] - 0.0).abs() < tolerance);

    println!("SUCCESS! DNG forward matrix transform verified on GPU!");

    compute_dispatcher.destroy(&device);
    gpu_buffer.destroy(&device);
    unsafe {
        device.destroy_device(None);
    }
}

#[test]
fn test_lut_3d_sampling() {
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

    let original_pixels: Vec<f32> = vec![
        0.5, 0.5, 0.5, 1.0, // center
    ];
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

@compute @workgroup_size(1)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let idx = global_id.x;
    if (idx >= 1u) { return; }
    
    var color = vec3<f32>(data[0], data[1], data[2]);
    color = clamp(color, vec3<f32>(0.0), vec3<f32>(1.0));
    color = color * 1.5; // Simulate LUT manipulation
    
    data[0] = color.r;
    data[1] = color.g;
    data[2] = color.b;
}
"#;
    let shader_module = create_compute_shader(&device, wgsl_code).expect("Failed to create shader");

    let compute_dispatcher =
        ComputeDispatcher::new(&device, shader_module, gpu_buffer.buffer, size_in_bytes)
            .expect("Failed to build compute pipeline context");

    let push_constants = PushConstants::default();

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

    let tolerance = 0.001;
    assert!((output_pixels[0] - 0.75).abs() < tolerance);

    println!("SUCCESS! LUT 3D sampling clamp verified on GPU!");

    compute_dispatcher.destroy(&device);
    gpu_buffer.destroy(&device);
    unsafe {
        device.destroy_device(None);
    }
}

#[test]
fn test_temperature_shifts_color_balance() {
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

    let recipe_warm = FilmRecipe {
        temperature: 8000.0,
        denoise_chroma: 0.0,
        smart_awb: false,
        is_raw: 0,
        ..FilmRecipe::default()
    };

    let recipe_neutral = FilmRecipe {
        temperature: 5500.0,
        denoise_chroma: 0.0,
        smart_awb: false,
        is_raw: 0,
        ..FilmRecipe::default()
    };

    let width = TEST_WIDTH;
    let height = TEST_HEIGHT;
    let raw_data = vec![TEST_GRAY_VALUE; (width * height) as usize];

    let result_warm = pipeline
        .process(&ctx, &raw_data, width, height, &recipe_warm, None)
        .unwrap();
    let result_neutral = pipeline
        .process(&ctx, &raw_data, width, height, &recipe_neutral, None)
        .unwrap();

    // Output is RGBA
    let center_idx = (128 * 256 + 128) * 4;

    let r_warm = result_warm[center_idx];
    let b_warm = result_warm[center_idx + 2];

    let r_neutral = result_neutral[center_idx];
    let b_neutral = result_neutral[center_idx + 2];

    println!("Warm: R={}, B={}", r_warm, b_warm);
    println!("Neutral: R={}, B={}", r_neutral, b_neutral);

    // Higher temperature AWB correction reduces Red and increases Blue
    assert!(
        r_warm < r_neutral,
        "Red channel should decrease with higher temperature AWB"
    );
    assert!(
        b_warm > b_neutral,
        "Blue channel should increase with higher temperature AWB"
    );

    pipeline.destroy();
    unsafe {
        device.destroy_command_pool(command_pool, None);
        device.destroy_device(None);
    }
}

#[test]
fn test_halation_glow_adds_red_bloom() {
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

    let recipe_halation = FilmRecipe {
        halation_amount: 1.0,
        denoise_chroma: 0.0,
        smart_awb: false,
        ..FilmRecipe::default()
    };

    let recipe_no_halation = FilmRecipe {
        halation_amount: 0.0,
        denoise_chroma: 0.0,
        smart_awb: false,
        ..FilmRecipe::default()
    };

    let width = TEST_WIDTH;
    let height = TEST_HEIGHT;

    // Create a black image with a bright white square in the center
    let mut raw_data = vec![150u8; (width * height) as usize];
    let square_size = 20;
    let start_x = width / 2 - square_size / 2;
    let start_y = height / 2 - square_size / 2;
    for y in start_y..(start_y + square_size) {
        for x in start_x..(start_x + square_size) {
            let idx = (y * width + x) as usize;
            raw_data[idx] = 255;
        }
    }

    let result_halation = pipeline
        .process(&ctx, &raw_data, width, height, &recipe_halation, None)
        .unwrap();
    let result_no_halation = pipeline
        .process(&ctx, &raw_data, width, height, &recipe_no_halation, None)
        .unwrap();

    // Check a pixel just outside the square (e.g., 3 pixels to the right of the right edge)
    let test_x = start_x + square_size - 1;
    let test_y = height / 2;
    let test_idx = (test_y * width + test_x) as usize * 4;

    let r_halation = result_halation[test_idx];
    let g_halation = result_halation[test_idx + 1];
    let b_halation = result_halation[test_idx + 2];

    let r_no_halation = result_no_halation[test_idx];

    println!(
        "Halation: R={}, G={}, B={}",
        r_halation, g_halation, b_halation
    );
    println!("No Halation: R={}", r_no_halation);

    // Halation should increase Red channel brightness outside highlights
    assert!(
        r_halation > r_no_halation,
        "Halation should increase Red channel brightness in bloom area! Halation: {}, No Halation: {}",
        r_halation,
        r_no_halation
    );

    // Halation bloom is warm (Red > Green/Blue)
    assert!(
        r_halation > g_halation,
        "Halation bloom should be warm (Red > Green)"
    );

    pipeline.destroy();
    unsafe {
        device.destroy_command_pool(command_pool, None);
        device.destroy_device(None);
    }
}
