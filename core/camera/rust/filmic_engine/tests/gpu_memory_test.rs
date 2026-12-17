use ash::vk;
use filmic_engine::vulkan::{engine::VulkanEngine, memory::GpuBuffer};

const DEFAULT_QUEUE_PRIORITY: f32 = 1.0;
const TEST_BUFFER_FLOATS: [f32; 6] = [0.5, 1.0, 1.5, 2.0, 2.5, 3.0];
const TWO_FLOATS: usize = 2;
const THREE_FLOATS: usize = 3;
const OVERFLOW_FLOATS: [f32; 3] = [1.0, 2.0, 3.0];
const CONCURRENT_BUFFER_BYTES: u64 = 1024;
const CONCURRENT_BUFFER_COUNT: usize = 10;
const CONCURRENT_PATTERN_LEN: usize = 10;
const LAST_PATTERN_INDEX: usize = 9;
const IDX_POS_INF: usize = 0;
const IDX_NEG_INF: usize = 1;
const IDX_F32_MAX: usize = 2;
const IDX_MIN_POS: usize = 3;
const IDX_POS_ZERO: usize = 4;
const IDX_NEG_ZERO: usize = 5;

static VULKAN_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn setup_vulkan() -> Option<(
    std::sync::MutexGuard<'static, ()>,
    VulkanEngine,
    ash::Device,
    vk::PhysicalDevice,
)> {
    let guard = match VULKAN_TEST_LOCK.lock() {
        Ok(g) => g,
        Err(poisoned) => poisoned.into_inner(),
    };
    let engine = match VulkanEngine::new() {
        Ok(engine) => engine,
        Err(err) => {
            eprintln!("VulkanEngine::new unavailable: {err}");
            return None;
        }
    };
    let (p_device, _) = match engine.pick_physical_device() {
        Ok(picked) => picked,
        Err(err) => {
            eprintln!("Vulkan physical device unavailable: {err}");
            return None;
        }
    };

    let priorities = [DEFAULT_QUEUE_PRIORITY];
    let queue_info = vk::DeviceQueueCreateInfo::default()
        .queue_family_index(0)
        .queue_priorities(&priorities);

    let extension_names: Vec<*const std::ffi::c_char> = {
        #[cfg(target_vendor = "apple")]
        {
            vec![c"VK_KHR_portability_subset".as_ptr()]
        }
        #[cfg(not(target_vendor = "apple"))]
        {
            vec![]
        }
    };

    let create_info = vk::DeviceCreateInfo::default()
        .queue_create_infos(std::slice::from_ref(&queue_info))
        .enabled_extension_names(&extension_names);

    // SAFETY: p_device and create_info are valid handles and pointers for the duration of create_device.
    let device = match unsafe { engine.instance.create_device(p_device, &create_info, None) } {
        Ok(dev) => dev,
        Err(err) => {
            eprintln!("Vulkan create_device failed: {err}");
            return None;
        }
    };

    Some((guard, engine, device, p_device))
}

#[test]
fn test_vulkan_buffer_allocation_and_mapping() {
    let Some((_guard, engine, device, p_device)) = setup_vulkan() else {
        eprintln!("SKIPPED: Vulkan not available");
        return;
    };
    let test_data: Vec<f32> = TEST_BUFFER_FLOATS.to_vec();
    let size_in_bytes = (test_data.len() * size_of::<f32>()) as u64;

    let gpu_buffer = GpuBuffer::new(
        &engine.instance,
        p_device,
        &device,
        size_in_bytes,
        vk::BufferUsageFlags::STORAGE_BUFFER,
    )
    .expect("Vulkan failed to allocate VRAM buffer!");

    gpu_buffer.write_data(&device, &test_data).unwrap();
    let downloaded_data: Vec<f32> = gpu_buffer.read_data(&device, test_data.len()).unwrap();

    assert_eq!(test_data, downloaded_data);
    gpu_buffer.destroy(&device);
    // SAFETY: All child Vulkan buffers allocated from device have been destroyed.
    unsafe {
        device.destroy_device(None);
    }
}

#[test]
fn test_memory_out_of_bounds_write_protection() {
    let Some((_guard, engine, device, p_device)) = setup_vulkan() else {
        eprintln!("SKIPPED: Vulkan not available");
        return;
    };

    let size_in_bytes = (TWO_FLOATS * size_of::<f32>()) as u64;
    let gpu_buffer = GpuBuffer::new(
        &engine.instance,
        p_device,
        &device,
        size_in_bytes,
        vk::BufferUsageFlags::STORAGE_BUFFER,
    )
    .unwrap();

    let overflow_data: Vec<f32> = OVERFLOW_FLOATS.to_vec();
    let result = gpu_buffer.write_data(&device, &overflow_data);

    let err = result
        .as_ref()
        .expect_err("Vulkan engine MUST block out of bounds writes!");
    log::debug!("Expected error: {err:?}");
    assert_eq!(
        result.unwrap_err().to_string(),
        "Input data exceeds capacity of GPU buffer!"
    );

    gpu_buffer.destroy(&device);
    // SAFETY: All child Vulkan buffers allocated from device have been destroyed.
    unsafe {
        device.destroy_device(None);
    }
}

#[test]
fn test_memory_out_of_bounds_read_protection() {
    let Some((_guard, engine, device, p_device)) = setup_vulkan() else {
        eprintln!("SKIPPED: Vulkan not available");
        return;
    };

    let size_in_bytes = (TWO_FLOATS * size_of::<f32>()) as u64;
    let gpu_buffer = GpuBuffer::new(
        &engine.instance,
        p_device,
        &device,
        size_in_bytes,
        vk::BufferUsageFlags::STORAGE_BUFFER,
    )
    .unwrap();

    let result = gpu_buffer.read_data::<f32>(&device, THREE_FLOATS);

    let err = result.as_ref().unwrap_err();
    log::debug!("Expected error: {err:?}");
    assert_eq!(
        result.unwrap_err().to_string(),
        "Read request exceeds GPU buffer capacity."
    );

    gpu_buffer.destroy(&device);
    // SAFETY: All child Vulkan buffers allocated from device have been destroyed.
    unsafe {
        device.destroy_device(None);
    }
}

#[test]
fn test_concurrent_buffer_lifecycles() {
    let Some((_guard, engine, device, p_device)) = setup_vulkan() else {
        eprintln!("SKIPPED: Vulkan not available");
        return;
    };

    let mut buffers = Vec::new();
    for _ in 0..CONCURRENT_BUFFER_COUNT {
        buffers.push(
            GpuBuffer::new(
                &engine.instance,
                p_device,
                &device,
                CONCURRENT_BUFFER_BYTES,
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )
            .unwrap(),
        );
    }

    for (i, buffer) in buffers.iter().enumerate() {
        let idx_f32 = f32::from(u16::try_from(i).expect("index fits in u16"));
        let pattern = vec![idx_f32; CONCURRENT_PATTERN_LEN];
        buffer.write_data(&device, &pattern).unwrap();
    }

    for (i, buffer) in buffers.iter().enumerate() {
        let idx_f32 = f32::from(u16::try_from(i).expect("index fits in u16"));
        let downloaded: Vec<f32> = buffer.read_data(&device, CONCURRENT_PATTERN_LEN).unwrap();
        assert_eq!(downloaded[0].to_bits(), idx_f32.to_bits());
        assert_eq!(downloaded[LAST_PATTERN_INDEX].to_bits(), idx_f32.to_bits());
        buffer.destroy(&device);
    }

    // SAFETY: All child Vulkan buffers allocated from device have been destroyed.
    unsafe {
        device.destroy_device(None);
    }
}

#[test]
fn test_extreme_floating_point_preservation() {
    let Some((_guard, engine, device, p_device)) = setup_vulkan() else {
        eprintln!("SKIPPED: Vulkan not available");
        return;
    };

    let extreme_data: Vec<f32> = vec![
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::MAX,
        f32::MIN_POSITIVE,
        0.0,
        -0.0,
    ];
    let size_in_bytes = (extreme_data.len() * size_of::<f32>()) as u64;

    let gpu_buffer = GpuBuffer::new(
        &engine.instance,
        p_device,
        &device,
        size_in_bytes,
        vk::BufferUsageFlags::STORAGE_BUFFER,
    )
    .unwrap();
    gpu_buffer.write_data(&device, &extreme_data).unwrap();

    let downloaded: Vec<f32> = gpu_buffer.read_data(&device, extreme_data.len()).unwrap();

    assert!(
        downloaded[IDX_POS_INF].is_infinite() && downloaded[IDX_POS_INF].is_sign_positive(),
        "index 0 must be +infinity, got {}",
        downloaded[IDX_POS_INF]
    );
    assert!(
        downloaded[IDX_NEG_INF].is_infinite() && downloaded[IDX_NEG_INF].is_sign_negative(),
        "index 1 must be -infinity, got {}",
        downloaded[IDX_NEG_INF]
    );
    assert_eq!(
        extreme_data[IDX_F32_MAX].to_bits(),
        downloaded[IDX_F32_MAX].to_bits(),
        "f32::MAX must roundtrip"
    );
    assert_eq!(
        extreme_data[IDX_MIN_POS].to_bits(),
        downloaded[IDX_MIN_POS].to_bits(),
        "f32::MIN_POSITIVE must roundtrip"
    );
    assert!(
        (downloaded[IDX_POS_ZERO] - 0.0).abs() <= f32::EPSILON,
        "0.0 must roundtrip"
    );
    assert!(
        (downloaded[IDX_NEG_ZERO] - 0.0).abs() <= f32::EPSILON,
        "-0.0 must roundtrip as 0.0"
    );

    gpu_buffer.destroy(&device);
    // SAFETY: All child Vulkan buffers allocated from device have been destroyed.
    unsafe {
        device.destroy_device(None);
    }
}

#[test]
fn test_nan_gpu_roundtrip() {
    let Some((_guard, engine, device, p_device)) = setup_vulkan() else {
        eprintln!("SKIPPED: Vulkan not available");
        return;
    };

    let nan_data: Vec<f32> = vec![f32::NAN];
    let size_in_bytes = size_of::<f32>() as u64;

    let gpu_buffer = GpuBuffer::new(
        &engine.instance,
        p_device,
        &device,
        size_in_bytes,
        vk::BufferUsageFlags::STORAGE_BUFFER,
    )
    .expect("NaN buffer allocation");
    gpu_buffer
        .write_data(&device, &nan_data)
        .expect("write NaN");

    let downloaded: Vec<f32> = gpu_buffer.read_data(&device, 1).expect("read NaN");
    assert!(
        downloaded[0].is_nan(),
        "NaN must survive GPU roundtrip, got {}",
        downloaded[0]
    );

    gpu_buffer.destroy(&device);
    // SAFETY: All child Vulkan buffers allocated from device have been destroyed.
    unsafe {
        device.destroy_device(None);
    }
}
