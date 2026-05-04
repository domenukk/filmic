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

#[allow(non_snake_case)]
#[no_mangle]
pub extern "system" fn Java_com_google_jetpackcamera_core_camera_FilmicEngine_bindSurface<
    'local,
>(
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

#[allow(non_snake_case)]
#[no_mangle]
pub extern "system" fn Java_com_google_jetpackcamera_core_camera_FilmicEngine_dispatchRawFrame<
    'local,
>(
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
    let usage = AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN;

    let result = unsafe {
        ndk_sys::AHardwareBuffer_lock(ahb_ptr, usage, -1, std::ptr::null(), &mut virtual_address)
    };

    if result == 0 {
        // Successfully locked!

        #[cfg(feature = "testing")]
        {
            if let Some(cache_dir_mutex) = crate::CACHE_DIR.get() {
                if let Ok(cache_dir) = cache_dir_mutex.lock() {
                    if !cache_dir.is_empty() {
                        let mut desc = unsafe { std::mem::zeroed() };
                        unsafe { ndk_sys::AHardwareBuffer_describe(ahb_ptr, &mut desc) };

                        let width = desc.width;
                        let height = desc.height;
                        let stride = desc.stride;

                        let data_size = (stride * height * 2) as usize;
                        let data_slice = unsafe {
                            std::slice::from_raw_parts(virtual_address as *const u8, data_size)
                        };

                        let mut rgb_buffer = crate::pipeline::RgbBuffer::new(width, height);

                        for y in 0..height {
                            for x in 0..width {
                                let offset = (y * stride + x) as usize * 2;
                                let out_idx = ((y * width) + x) as usize * 3;

                                if offset + 1 < data_size && out_idx + 2 < rgb_buffer.pixels.len() {
                                    let pixel = u16::from_le_bytes([
                                        data_slice[offset],
                                        data_slice[offset + 1],
                                    ]);
                                    let val = (pixel >> 2) as u8;
                                    rgb_buffer.pixels[out_idx] = val;
                                    rgb_buffer.pixels[out_idx + 1] = val;
                                    rgb_buffer.pixels[out_idx + 2] = val;
                                }
                            }
                        }

                        if let Ok(jpeg_bytes) = encode_jpeg(&rgb_buffer) {
                            let count = crate::FRAME_COUNTER
                                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                            let file_path = format!("{}/frame_dump_{}.jpeg", *cache_dir, count);
                            let _ = std::fs::write(&file_path, jpeg_bytes);
                        }
                    }
                }
            }
        }

        unsafe {
            ndk_sys::AHardwareBuffer_unlock(ahb_ptr, std::ptr::null_mut());
        }
    }
}

#[allow(non_snake_case)]
#[no_mangle]
pub extern "system" fn Java_com_google_jetpackcamera_core_camera_FilmicEngine_setThermalThrottlingNative<
    'local,
>(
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

#[allow(non_snake_case)]
#[no_mangle]
pub extern "system" fn Java_com_google_jetpackcamera_core_camera_FilmicEngine_updateRecipeNative<
    'local,
>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
    temperature: f32,
    tint: f32,
    shadow_lift: f32,
    highlight_rolloff: f32,
    clarity: f32,
    denoise_chroma: f32,
    vignette_amount: f32,
    hdr_intensity: f32,
    curves_midpoint: f32,
    light_leak_intensity: f32,
    halation_amount: f32,
    grain_amount: f32,
) {
    let mut recipe = get_active_recipe();
    recipe.temperature = temperature;
    recipe.tint = tint;
    recipe.shadow_lift = shadow_lift;
    recipe.highlight_rolloff = highlight_rolloff;
    recipe.clarity = clarity;
    recipe.denoise_chroma = denoise_chroma;
    recipe.vignette_amount = vignette_amount;
    recipe.hdr_intensity = hdr_intensity;
    recipe.curves_midpoint = curves_midpoint;
    recipe.light_leak_intensity = light_leak_intensity;
    recipe.halation_amount = halation_amount;
    recipe.grain_amount = grain_amount;
}

#[allow(non_snake_case)]
#[no_mangle]
pub extern "system" fn Java_com_google_jetpackcamera_core_camera_FilmicEngine_loadLutNative<
    'local,
>(
    mut env: JNIEnv<'local>,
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

#[allow(non_snake_case)]
#[no_mangle]
pub extern "system" fn Java_com_google_jetpackcamera_core_camera_FilmicEngine_processExternalRawBytesNative<
    'local,
>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
    j_bytes: JByteArray<'local>,
) -> jni::sys::jbyteArray {
    if j_bytes.is_null() {
        return std::ptr::null_mut();
    }

    if let Ok(elements) = env.convert_byte_array(&j_bytes) {
        let recipe = get_active_recipe();
        // Because we bypass Android's ImageDecoder, we receive pure .dng bytes from the filesystem!
        // In a full implementation, we use `nef` or `dng` TIFF parsers to extract CFA Bayer bytes here.
        // For processing, we decode to rgb_data and run the pipeline.

        let jpeg_data = crate::pipeline::process_external_raw_bytes(elements, recipe);

        if let Ok(byte_array) = env.byte_array_from_slice(&jpeg_data) {
            return byte_array.into_raw();
        }
    }
    std::ptr::null_mut()
}
