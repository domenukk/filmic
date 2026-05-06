#![cfg(target_os = "android")]

use std::sync::{Mutex, OnceLock};

use jni::{
    objects::{JByteArray, JClass, JObject},
    JNIEnv,
};
use ndk::native_window::NativeWindow;

use crate::{pipeline::encode_jpeg, recipe::get_active_recipe, vulkan};

const AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN: u64 = 0x3;

static VULKAN_CONTEXT: OnceLock<Mutex<Option<vulkan::VulkanContext>>> = OnceLock::new();

pub fn get_vulkan_context() -> &'static Mutex<Option<vulkan::VulkanContext>> {
    VULKAN_CONTEXT.get_or_init(|| Mutex::new(None))
}

#[export_name = "Java_com_google_jetpackcamera_core_camera_FilmicEngine_bindSurface"]
pub extern "system" fn java_bind_surface<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
    surface: JObject<'local>,
) {
    if surface.is_null() {
        return;
    }

    let native_window =
        unsafe { NativeWindow::from_surface(env.get_native_interface(), surface.as_raw()) };
    if let Some(window) = native_window {
        // Prepare Vulkan (Ash) context around the native HardwareBuffer window.
        if let Ok(context) = vulkan::VulkanContext::new(&window) {
            if let Ok(mut guard) = get_vulkan_context().lock() {
                *guard = Some(context);
            }
        }
    }
}

#[export_name = "Java_com_google_jetpackcamera_core_camera_FilmicEngine_dispatchRawFrame"]
pub extern "system" fn java_dispatch_raw_frame<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
    buffer: JObject<'local>,
) {
    if buffer.is_null() {
        return;
    }

    let ahb_ptr = unsafe {
        ndk_sys::AHardwareBuffer_fromHardwareBuffer(env.get_native_interface(), buffer.as_raw())
    };
    if ahb_ptr.is_null() {
        return;
    }

    unsafe {
        ndk_sys::AHardwareBuffer_acquire(ahb_ptr);
    }

    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;

    if let Ok(mut buffer) = crate::get_zsl_buffer().lock() {
        buffer.push_back(crate::ZslFrame {
            ptr: ahb_ptr,
            timestamp_ns: timestamp,
        });

        if buffer.len() > 10 {
            if let Some(old_frame) = buffer.pop_front() {
                unsafe {
                    ndk_sys::AHardwareBuffer_release(old_frame.ptr);
                }
            }
        }
    }
}

#[export_name = "Java_com_google_jetpackcamera_core_camera_FilmicEngine_setThermalThrottlingNative"]
pub extern "system" fn java_set_thermal_throttling_native<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
    throttled: jni::sys::jboolean,
) {
    if let Ok(mut guard) = get_vulkan_context().lock() {
        if let Some(ctx) = guard.as_mut() {
            ctx.set_thermal_throttling(throttled != 0);
        }
    }
}

#[export_name = "Java_com_google_jetpackcamera_core_camera_FilmicEngine_updateRecipeNative"]
pub extern "system" fn java_update_recipe_native<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
    temperature: f32,
    tint: f32,
    shadow_lift: f32,
    highlight_rolloff: f32,
    saturation: f32,
    contrast: f32,
    clarity: f32,
    sharpening: f32,
    denoise_chroma: f32,
    denoise_luma: f32,
    vignette_amount: f32,
    hdr_intensity: f32,
    curves_midpoint: f32,
    light_leak_intensity: f32,
    halation_amount: f32,
    grain_amount: f32,
    iso: jni::sys::jint,
    exposure_compensation: f32,
) {
    let mut recipe = get_active_recipe();
    recipe.temperature = temperature;
    recipe.tint = tint;
    recipe.shadow_lift = shadow_lift;
    recipe.highlight_rolloff = highlight_rolloff;
    recipe.saturation = saturation;
    recipe.contrast = contrast;
    recipe.clarity = clarity;
    recipe.sharpening = sharpening;
    recipe.denoise_chroma = denoise_chroma;
    recipe.denoise_luma = denoise_luma;
    recipe.vignette_amount = vignette_amount;
    recipe.hdr_intensity = hdr_intensity;
    recipe.curves_midpoint = curves_midpoint;
    recipe.light_leak_intensity = light_leak_intensity;
    recipe.halation_amount = halation_amount;
    recipe.grain_amount = grain_amount;
    recipe.iso = iso as u32;
    recipe.exposure_compensation = exposure_compensation;
}

#[export_name = "Java_com_google_jetpackcamera_core_camera_FilmicEngine_loadLutNative"]
pub extern "system" fn java_load_lut_native<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
    j_bytes: JByteArray<'local>,
) {
    if j_bytes.is_null() {
        return;
    }

    if let Ok(elements) = env.convert_byte_array(j_bytes) {
        crate::load_lut(elements);
    }
}

#[export_name = "Java_com_google_jetpackcamera_core_camera_FilmicEngine_processExternalRawBytesNative"]
pub extern "system" fn java_process_external_raw_bytes_native<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
    j_buffer: JObject<'local>,
    width: jni::sys::jint,
    height: jni::sys::jint,
) -> jni::sys::jbyteArray {
    if j_buffer.is_null() {
        return std::ptr::null_mut();
    }

    if let Ok(direct_addr) = env.get_direct_buffer_address((&j_buffer).into()) {
        if let Ok(capacity) = env.get_direct_buffer_capacity((&j_buffer).into()) {
            let slice = unsafe { std::slice::from_raw_parts(direct_addr, capacity) };
            let recipe = get_active_recipe();
            // Because we bypass Android's ImageDecoder, we receive pure .dng bytes from the filesystem!
            // In a full implementation, we use `nef` or `dng` TIFF parsers to extract CFA Bayer bytes here.
            // For processing, we decode to rgb_data and run the pipeline.

            let jpeg_data = crate::pipeline::process_external_raw_bytes_slice(
                slice,
                recipe.clone(),
                width as u32,
                height as u32,
            );

            if let Ok(byte_array) = env.byte_array_from_slice(&jpeg_data) {
                return byte_array.into_raw();
            }
        }
    }
    std::ptr::null_mut()
}

#[export_name = "Java_com_google_jetpackcamera_core_camera_FilmicEngine_captureRetroactiveFrameNative"]
pub extern "system" fn java_capture_retroactive_frame<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
) -> jni::sys::jbyteArray {
    let frame = if let Ok(mut buffer) = crate::get_zsl_buffer().lock() {
        buffer.pop_back()
    } else {
        None
    };

    if let Some(zsl_frame) = frame {
        let mut virtual_address: *mut std::ffi::c_void = std::ptr::null_mut();
        let usage = 0x3u64; // AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN

        let lock_result = unsafe {
            ndk_sys::AHardwareBuffer_lock(
                zsl_frame.ptr,
                usage,
                -1,
                std::ptr::null(),
                &mut virtual_address,
            )
        };

        if lock_result == 0 && !virtual_address.is_null() {
            let mut description = ndk_sys::AHardwareBuffer_Desc {
                width: 0,
                height: 0,
                layers: 0,
                format: 0,
                usage: 0,
                stride: 0,
                rfu0: 0,
                rfu1: 0,
            };
            unsafe {
                ndk_sys::AHardwareBuffer_describe(zsl_frame.ptr, &mut description);
            }

            let size = (description.stride * description.height * 4) as usize; // Assuming RGBA8888 or similar for now, but RAW_SENSOR is usually different
            let slice = unsafe { std::slice::from_raw_parts(virtual_address as *const u8, size) };

            let recipe = get_active_recipe();
            let jpeg_data = crate::pipeline::process_external_raw_bytes_slice(
                slice,
                recipe.clone(),
                description.width,
                description.height,
            );

            unsafe {
                ndk_sys::AHardwareBuffer_unlock(zsl_frame.ptr, std::ptr::null_mut());
                ndk_sys::AHardwareBuffer_release(zsl_frame.ptr);
            }

            if let Ok(byte_array) = env.byte_array_from_slice(&jpeg_data) {
                return byte_array.into_raw();
            }
        } else {
            unsafe {
                ndk_sys::AHardwareBuffer_release(zsl_frame.ptr);
            }
        }
    }

    std::ptr::null_mut()
}

#[export_name = "Java_com_google_jetpackcamera_core_camera_FilmicEngine_captureHiResBurstNative"]
pub extern "system" fn java_capture_hi_res_burst_native<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    count: jni::sys::jint,
) -> jni::sys::jbyteArray {
    let frames = crate::pop_burst_frames(count as usize);
    if frames.is_empty() {
        return std::ptr::null_mut();
    }

    let mut slices = Vec::with_capacity(frames.len());
    let mut width = 0;
    let mut height = 0;

    for frame in &frames {
        let mut virtual_address: *mut std::ffi::c_void = std::ptr::null_mut();
        let usage = 0x3u64;

        let lock_result = unsafe {
            ndk_sys::AHardwareBuffer_lock(
                frame.ptr,
                usage,
                -1,
                std::ptr::null(),
                &mut virtual_address,
            )
        };

        if lock_result == 0 && !virtual_address.is_null() {
            let mut description = ndk_sys::AHardwareBuffer_Desc {
                width: 0,
                height: 0,
                layers: 0,
                format: 0,
                usage: 0,
                stride: 0,
                rfu0: 0,
                rfu1: 0,
            };
            unsafe {
                ndk_sys::AHardwareBuffer_describe(frame.ptr, &mut description);
            }
            width = description.width;
            height = description.height;

            let size = (description.stride * description.height * 4) as usize;
            let slice = unsafe { std::slice::from_raw_parts(virtual_address as *const u8, size) };
            // SAFETY: We keep the buffer locked until after merge_burst_frames.
            slices.push(slice);
        }
    }

    let mut result_ptr = std::ptr::null_mut();

    if !slices.is_empty() {
        // Merge the burst! (Zero-copy slices)
        let merged_raw = crate::pipeline::merge_burst_frames(slices, width, height);

        let recipe = get_active_recipe();
        let jpeg_data = crate::pipeline::process_external_raw_bytes_slice(
            &merged_raw,
            recipe.clone(),
            width,
            height,
        );

        if let Ok(byte_array) = env.byte_array_from_slice(&jpeg_data) {
            result_ptr = byte_array.into_raw();
        }
    }

    // Unlock and release all frames
    for frame in frames {
        unsafe {
            ndk_sys::AHardwareBuffer_unlock(frame.ptr, std::ptr::null_mut());
            ndk_sys::AHardwareBuffer_release(frame.ptr);
        }
    }

    result_ptr
}
