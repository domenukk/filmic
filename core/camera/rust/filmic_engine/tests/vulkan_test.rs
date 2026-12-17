use std::sync::Mutex;

use filmic_engine::{
    constants::{RGBA_CHANNELS, SPIRV_WORD_BYTES},
    vulkan::{engine::VulkanEngine, pipeline::create_compute_shader},
};

static VULKAN_TEST_LOCK: Mutex<()> = Mutex::new(());

const DEFAULT_QUEUE_PRIORITY: f32 = 1.0;
const LUT_TEST_SIZE: u32 = 16;
const UNIT_FLOAT: f32 = 1.0;

const SPIRV_MAGIC_NUMBER: u32 = 0x0723_0203;

#[test]
fn test_headless_vulkan_init() {
    let test_lock = match VULKAN_TEST_LOCK.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    let Ok(engine) = VulkanEngine::new() else {
        eprintln!("SKIPPED: Vulkan ICD not available on this host");
        drop(test_lock);
        return;
    };

    let (physical_device, name) = engine
        .pick_physical_device()
        .expect("Failed to locate any valid Vulkan Rendering Device!");
    assert_ne!(physical_device, ash::vk::PhysicalDevice::null());

    println!("Successfully Bootstrapped Headless Vulkan Context!");
    println!("Selected Render Device: {name:?}");
    drop(test_lock);
}

#[test]
fn test_pass_through_compute_shader_compilation() {
    let test_lock = match VULKAN_TEST_LOCK.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    let ycbcr_spv = include_bytes!(concat!(env!("OUT_DIR"), "/ycbcr_convert.spv"));
    let ycbcr_words: Vec<u32> = ycbcr_spv
        .as_chunks::<SPIRV_WORD_BYTES>()
        .0
        .iter()
        .copied()
        .map(u32::from_le_bytes)
        .collect();
    assert_eq!(
        ycbcr_words.first().copied(),
        Some(SPIRV_MAGIC_NUMBER),
        "ycbcr_convert.spv must start with valid SPIR-V magic number"
    );

    let Ok(engine) = VulkanEngine::new() else {
        eprintln!("SKIPPED: Vulkan ICD not available on this host");
        drop(test_lock);
        return;
    };
    let (physical_device, device_name) = engine
        .pick_physical_device()
        .expect("Failed to pick device");
    drop(device_name);

    let queue_family_index = 0;
    let queue_priorities = [DEFAULT_QUEUE_PRIORITY];
    let queue_create_info = ash::vk::DeviceQueueCreateInfo::default()
        .queue_family_index(queue_family_index)
        .queue_priorities(&queue_priorities);

    let device_create_info = ash::vk::DeviceCreateInfo::default()
        .queue_create_infos(std::slice::from_ref(&queue_create_info));

    // SAFETY: physical_device and device_create_info are valid for the duration of create_device.
    let device = unsafe {
        engine
            .instance
            .create_device(physical_device, &device_create_info, None)
            .expect("Device creation failed")
    };

    let passthrough_wgsl = filmic_engine::shaders::shader_bindings::passthrough::expand_source()
        .expect("expand passthrough");
    let shader =
        create_compute_shader(&device, passthrough_wgsl.as_ref()).expect("Failed to create shader");
    drop(shader);

    let ycbcr_info = ash::vk::ShaderModuleCreateInfo::default().code(&ycbcr_words);
    // SAFETY: ycbcr_info references valid SPIR-V words on the current stack frame.
    let ycbcr_module = unsafe {
        device
            .create_shader_module(&ycbcr_info, None)
            .expect("Failed to create YCbCr VkShaderModule from ycbcr_convert.tmpl.wgsl")
    };
    // SAFETY: ycbcr_module is not bound to any active pipeline and is destroyed once.
    unsafe {
        device.destroy_shader_module(ycbcr_module, None);
    }

    // SAFETY: All child Vulkan resources created on device have been destroyed.
    unsafe {
        device.destroy_device(None);
    }
    drop(test_lock);
}

/// The production 3D LUT upload path: allocating a `gpu-compute` [`Image3D`] and uploading a full
/// cube succeed, and a slice that is not a full cube is rejected. The uploaded contents are
/// checked end to end by `gpu_lut_parity_test`.
///
/// [`Image3D`]: gpu_compute::vulkan::Image3D
#[test]
fn test_lut_image_3d_allocation_and_staged_upload() {
    let test_lock = match VULKAN_TEST_LOCK.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    let ctx = match gpu_compute::vulkan::Context::new() {
        Ok(ctx) => ctx,
        Err(err) => {
            eprintln!("SKIPPED: Vulkan ICD not available on this host ({err})");
            drop(test_lock);
            return;
        }
    };
    let lut = gpu_compute::vulkan::Image3D::new(&ctx, LUT_TEST_SIZE)
        .expect("Failed to allocate 3D LUT image");
    let lut_floats =
        vec![UNIT_FLOAT; (LUT_TEST_SIZE * LUT_TEST_SIZE * LUT_TEST_SIZE) as usize * RGBA_CHANNELS];
    lut.write_data(&lut_floats)
        .expect("Staged upload to the 3D LUT image should succeed");
    assert!(
        lut.write_data(&lut_floats[..lut_floats.len() - RGBA_CHANNELS])
            .is_err(),
        "a LUT slice that is not a full cube must be rejected"
    );
    drop(test_lock);
}
