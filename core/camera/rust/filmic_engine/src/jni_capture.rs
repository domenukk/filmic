//! JNI capture entrypoints (`java_process_hardware_buffer_native` and `java_capture_hi_res_burst_native`).

use jni::{
    JNIEnv,
    objects::{JClass, JObject},
};

use super::{
    AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN, HardwareBufferGuard, ILLEGAL_ARGUMENT_EXCEPTION,
    RUNTIME_EXCEPTION, bytes_per_pixel, get_vulkan_context,
};
use crate::{pipeline::formats::OutputFormat, recipe::get_active_recipe};

#[unsafe(export_name = "Java_co_dmnk_filmic_core_camera_FilmicEngine_processHardwareBufferNative")]
pub extern "system" fn java_process_hardware_buffer_native<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    buffer: JObject<'local>,
    width: jni::sys::jint,
    height: jni::sys::jint,
) -> jni::sys::jbyteArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        if buffer.is_null() {
            throw_jni_exception!(env, ILLEGAL_ARGUMENT_EXCEPTION, "Buffer cannot be null");
            return std::ptr::null_mut();
        }
        if width <= 0 || height <= 0 {
            throw_jni_exception!(
                env,
                ILLEGAL_ARGUMENT_EXCEPTION,
                "Width and height must be strictly positive"
            );
            return std::ptr::null_mut();
        }
        match env.is_instance_of(&buffer, "android/hardware/HardwareBuffer") {
            Ok(true) => {}
            _ => {
                if let Err(e) = env.exception_clear() {
                    log::warn!("Failed to clear exception: {:?}", e);
                }
                throw_jni_exception!(
                    env,
                    ILLEGAL_ARGUMENT_EXCEPTION,
                    "Object is not an android/hardware/HardwareBuffer"
                );
                return std::ptr::null_mut();
            }
        }

        // SAFETY: `buffer` is a validated, non-null HardwareBuffer JNI object.
        let ahb_ptr = unsafe {
            ndk_sys::AHardwareBuffer_fromHardwareBuffer(env.get_native_interface(), buffer.as_raw())
        };
        if ahb_ptr.is_null() {
            throw_jni_exception!(env, ILLEGAL_ARGUMENT_EXCEPTION, "Invalid HardwareBuffer");
            return std::ptr::null_mut();
        }

        // SAFETY: We verified `ahb_ptr` is not null and comes from a valid JNI object.
        let mut guard = unsafe { HardwareBufferGuard::acquire(ahb_ptr) };

        // SAFETY: We pass a null rect to map the entire buffer. Fence -1 means no fence.
        match unsafe { guard.lock(AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN, -1, std::ptr::null()) } {
            Ok(virtual_address) => {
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
                // SAFETY: `guard.ptr` is a valid AHardwareBuffer.
                unsafe {
                    ndk_sys::AHardwareBuffer_describe(guard.ptr, &mut description);
                }

                let bpp = match bytes_per_pixel(description.format) {
                    Ok(b) => b,
                    Err(e) => {
                        throw_jni_exception!(
                            env,
                            RUNTIME_EXCEPTION,
                            format!("Unsupported pixel format: {}", e)
                        );
                        return std::ptr::null_mut();
                    }
                };
                let size = match description
                    .stride
                    .checked_mul(description.height)
                    .and_then(|v| v.checked_mul(bpp as u32))
                {
                    Some(s) => s as usize,
                    None => {
                        throw_jni_exception!(
                            env,
                            RUNTIME_EXCEPTION,
                            "Integer overflow calculating buffer size"
                        );
                        return std::ptr::null_mut();
                    }
                };
                // SAFETY: We locked the buffer successfully and computed its size
                // from the hardware buffer description. The slice is bounded by
                // `guard`'s lifetime, preventing use-after-unlock.
                let slice =
                    unsafe { std::slice::from_raw_parts(virtual_address as *const u8, size) };

                let recipe = get_active_recipe();
                let recipe_clone = recipe.clone();
                let w = width as u32;
                let h = height as u32;

                // Try to reuse the active VulkanContext
                let mut processed_bytes = None;
                if let Ok(mut vk_guard) = get_vulkan_context().lock() {
                    if let Some(ctx) = vk_guard.as_mut() {
                        match ctx.process_offline_capture(slice, w, h, &recipe_clone, 95) {
                            Ok(jpeg) => {
                                processed_bytes = Some(jpeg);
                            }
                            Err(e) => {
                                log::error!(
                                    "Vulkan offline capture failed: {}. Falling back to CPU.",
                                    e
                                );
                            }
                        }
                    }
                }

                let jpeg_bytes = match processed_bytes {
                    Some(bytes) => bytes,
                    None => {
                        // Fallback to standalone capture pipeline
                        match crate::pipeline::process_external_raw_bytes_slice(
                            slice,
                            &recipe_clone,
                            w,
                            h,
                            95,
                            OutputFormat::Jpeg,
                        ) {
                            Ok(data) => match data.jpeg {
                                Some(j) => j,
                                None => {
                                    throw_jni_exception!(
                                        env,
                                        RUNTIME_EXCEPTION,
                                        "JPEG output missing from pipeline"
                                    );
                                    return std::ptr::null_mut();
                                }
                            },
                            Err(e) => {
                                throw_jni_exception!(
                                    env,
                                    RUNTIME_EXCEPTION,
                                    format!("Failed to process hardware buffer: {}", e)
                                );
                                return std::ptr::null_mut();
                            }
                        }
                    }
                };
                match env.byte_array_from_slice(&jpeg_bytes) {
                    Ok(byte_array) => {
                        return byte_array.into_raw();
                    }
                    Err(e) => {
                        throw_jni_exception!(
                            env,
                            RUNTIME_EXCEPTION,
                            format!("Failed to create byte array: {}", e)
                        );
                        return std::ptr::null_mut();
                    }
                }
            }
            Err(e) => {
                log::error!("Failed to lock HardwareBuffer: {:?}", e);
                throw_jni_exception!(env, RUNTIME_EXCEPTION, "Failed to lock HardwareBuffer");
            }
        }

        std::ptr::null_mut()
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_core_camera_FilmicEngine_captureHiResBurstNative")]
pub extern "system" fn java_capture_hi_res_burst_native<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    count: jni::sys::jint,
) -> jni::sys::jbyteArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        if count <= 0 {
            throw_jni_exception!(
                env,
                ILLEGAL_ARGUMENT_EXCEPTION,
                "Burst count must be strictly positive"
            );
            return std::ptr::null_mut();
        }

        let mut frames = crate::pop_burst_frames(count as usize);
        if frames.is_empty() {
            return std::ptr::null_mut();
        }

        let mut slices = Vec::with_capacity(frames.len());
        let mut width = 0;
        let mut height = 0;

        for frame in &mut frames {
            // SAFETY: We pass a null rect to map the entire buffer safely.
            match unsafe {
                frame
                    .guard
                    .lock(AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN, -1, std::ptr::null())
            } {
                Ok(virtual_address) => {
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
                    // SAFETY: `frame.guard.ptr` is a valid AHardwareBuffer.
                    unsafe {
                        ndk_sys::AHardwareBuffer_describe(frame.guard.ptr, &mut description);
                    }
                    width = description.width;
                    height = description.height;

                    let bpp = match bytes_per_pixel(description.format) {
                        Ok(b) => b,
                        Err(e) => {
                            throw_jni_exception!(
                                env,
                                RUNTIME_EXCEPTION,
                                format!("Unsupported pixel format: {}", e)
                            );
                            return std::ptr::null_mut();
                        }
                    };
                    let size = match description
                        .stride
                        .checked_mul(description.height)
                        .and_then(|v| v.checked_mul(bpp as u32))
                    {
                        Some(s) => s as usize,
                        None => {
                            throw_jni_exception!(
                                env,
                                RUNTIME_EXCEPTION,
                                "Integer overflow calculating buffer size"
                            );
                            return std::ptr::null_mut();
                        }
                    };
                    // SAFETY: We locked the buffer successfully and got its size from the description.
                    // The returned slice is only used within the lifetime of the `frames` vector which owns
                    // the HardwareBufferGuard. It will not outlive the lock, preventing Use-After-Free.
                    let slice =
                        unsafe { std::slice::from_raw_parts(virtual_address as *const u8, size) };
                    slices.push(slice);
                }
                Err(e) => {
                    throw_jni_exception!(
                        env,
                        RUNTIME_EXCEPTION,
                        format!("Failed to lock HardwareBuffer: {}", e)
                    );
                    return std::ptr::null_mut();
                }
            }
        }

        let mut result_ptr = std::ptr::null_mut();

        if !slices.is_empty() {
            let recipe = get_active_recipe();
            let recipe_clone = recipe.clone();

            // Merge frames first
            let merged_raw_result = crate::pipeline::raw::merge_burst_frames(slices, width, height);
            let merged_raw = match merged_raw_result {
                Ok(data) => data,
                Err(e) => {
                    throw_jni_exception!(
                        env,
                        RUNTIME_EXCEPTION,
                        format!("Failed to merge burst frames: {}", e)
                    );
                    return std::ptr::null_mut();
                }
            };

            // Try to reuse the active VulkanContext
            let mut processed_bytes = None;
            if let Ok(mut guard) = get_vulkan_context().lock() {
                if let Some(ctx) = guard.as_mut() {
                    match ctx.process_offline_capture(
                        merged_raw.as_ref(),
                        width,
                        height,
                        &recipe_clone,
                        95,
                    ) {
                        Ok(jpeg) => {
                            processed_bytes = Some(jpeg);
                        }
                        Err(e) => {
                            let msg = format!(
                                "Active context burst capture failed: {}. Falling back.",
                                e
                            );
                            let msg_c = std::ffi::CString::new(msg).unwrap_or_else(|e| {
                                log::error!("Fallback used due to: {:?}", e);
                                c"Fallback burst capture".into()
                            });
                            // SAFETY: CString pointer and static tag are valid for the NDK log call.
                            unsafe {
                                ndk_sys::__android_log_print(
                                    ndk_sys::android_LogPriority::ANDROID_LOG_WARN.0 as _, // WARN
                                    b"RustFilmic\0".as_ptr() as *const std::ffi::c_char,
                                    msg_c.as_ptr(),
                                );
                            }
                        }
                    }
                }
            }

            let jpeg_bytes = match processed_bytes {
                Some(bytes) => bytes,
                None => {
                    // Fallback to standalone capture pipeline
                    match crate::pipeline::process_external_raw_bytes_slice(
                        merged_raw.as_ref(),
                        &recipe_clone,
                        width,
                        height,
                        95,
                        OutputFormat::Jpeg,
                    ) {
                        Ok(data) => match data.jpeg {
                            Some(j) => j,
                            None => {
                                throw_jni_exception!(
                                    env,
                                    RUNTIME_EXCEPTION,
                                    "JPEG output missing from pipeline"
                                );
                                return std::ptr::null_mut();
                            }
                        },
                        Err(e) => {
                            throw_jni_exception!(
                                env,
                                RUNTIME_EXCEPTION,
                                format!("Failed to process burst: {}", e)
                            );
                            return std::ptr::null_mut();
                        }
                    }
                }
            };
            match env.byte_array_from_slice(&jpeg_bytes) {
                Ok(byte_array) => {
                    result_ptr = byte_array.into_raw();
                }
                Err(e) => {
                    throw_jni_exception!(
                        env,
                        RUNTIME_EXCEPTION,
                        format!("Failed to create byte array: {}", e)
                    );
                }
            }
        }

        result_ptr
    })
}
