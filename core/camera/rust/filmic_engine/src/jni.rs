#![cfg(target_os = "android")]

use jni::objects::{JByteArray, JClass, JObject};
use jni::JNIEnv;
use ndk::native_window::NativeWindow;
use std::sync::{Mutex, OnceLock};

use crate::recipe::get_active_recipe;
use crate::vulkan;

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

    let mut virtual_address: *mut std::ffi::c_void = std::ptr::null_mut();
    let usage = 0x3u64; // AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN

    let result = unsafe {
        ndk_sys::AHardwareBuffer_lock(ahb_ptr, usage, -1, std::ptr::null(), &mut virtual_address)
    };

    if result == 0 {
        // Successfully locked!

        unsafe {
            ndk_sys::AHardwareBuffer_unlock(ahb_ptr, std::ptr::null_mut());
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
    mut env: JNIEnv<'local>,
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

            let jpeg_data = crate::pipeline::process_external_raw_bytes(
                slice.to_vec(),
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
