#![cfg(target_os = "android")]
#![deny(clippy::undocumented_unsafe_blocks)]

use std::sync::{Mutex, OnceLock};

use jni::{
    JNIEnv,
    objects::{JClass, JObject},
};

use crate::{pipeline::formats::OutputFormat, recipe::get_active_recipe, vulkan};

const MAX_ZSL_FRAMES: usize = 10;
static RAW_ZSL_ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

const ILLEGAL_ARGUMENT_EXCEPTION: &str = "java/lang/IllegalArgumentException";
const RUNTIME_EXCEPTION: &str = "java/lang/RuntimeException";

macro_rules! throw_jni_exception {
    ($env:expr, $class:expr, $msg:expr) => {
        if let Err(_e) = $env.throw_new($class, $msg) {
            // SAFETY: Static null-terminated byte string pointers are valid for the NDK log call.
            unsafe {
                ndk_sys::__android_log_print(
                    ndk_sys::android_LogPriority::ANDROID_LOG_ERROR.0 as _,
                    b"RustFilmic\0".as_ptr() as *const std::ffi::c_char,
                    b"Failed to throw JNI Exception\0".as_ptr() as *const std::ffi::c_char,
                );
            }
        }
    };
}

macro_rules! jni_boundary {
    ($env:expr, $default:expr, $block:block) => {
        // SAFETY: `AssertUnwindSafe` is used here because the JNI boundary
        // catches panics to prevent unwinding across the FFI boundary (which is UB).
        // While the $block captures mutable references (e.g. JNIEnv) that are not
        // explicitly `UnwindSafe`, we never resume normal execution after a panic
        // — we throw a Java exception and return the $default sentinel,
        // ensuring no stale or inconsistent state is observed.
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| $block)).unwrap_or_else(|e| {
            log::error!("Fallback used due to: {:?}", e);
            throw_jni_exception!(
                $env,
                "java/lang/RuntimeException",
                "Fatal panic inside Filmic Engine native boundary"
            );
            $default
        })
    };
}

fn bytes_per_pixel(format: u32) -> Result<usize, String> {
    use ndk_sys::AHardwareBuffer_Format;
    match format {
        f if f == AHardwareBuffer_Format::AHARDWAREBUFFER_FORMAT_R8G8B8A8_UNORM.0
            || f == AHardwareBuffer_Format::AHARDWAREBUFFER_FORMAT_R8G8B8X8_UNORM.0 =>
        {
            Ok(4)
        }
        f if f == AHardwareBuffer_Format::AHARDWAREBUFFER_FORMAT_R8G8B8_UNORM.0 => Ok(3),
        f if f == AHardwareBuffer_Format::AHARDWAREBUFFER_FORMAT_R5G6B5_UNORM.0 => Ok(2),
        f if f == AHardwareBuffer_Format::AHARDWAREBUFFER_FORMAT_R16G16B16A16_FLOAT.0 => Ok(8),
        f if f == AHardwareBuffer_Format::AHARDWAREBUFFER_FORMAT_BLOB.0 => Ok(1),
        _ => Err(format!("Unknown AHardwareBuffer format: {format}")),
    }
}
const AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN: u64 =
    ndk_sys::AHardwareBuffer_UsageFlags::AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN.0;

static VULKAN_CONTEXT: OnceLock<Mutex<Option<vulkan::VulkanContext>>> = OnceLock::new();

/// Returns a reference to the lazily-initialized global [`VulkanContext`](vulkan::VulkanContext) mutex.
///
/// The `Mutex<Option<…>>` is created once via [`OnceLock`] and reused for the
/// lifetime of the process.
pub fn get_vulkan_context() -> &'static Mutex<Option<vulkan::VulkanContext>> {
    VULKAN_CONTEXT.get_or_init(|| Mutex::new(None))
}

#[derive(Debug)]
pub struct HardwareBufferGuard {
    pub ptr: *mut ndk_sys::AHardwareBuffer,
    locked: bool,
}

impl HardwareBufferGuard {
    /// Creates a new `HardwareBufferGuard`.
    ///
    /// # Safety
    ///
    /// The `ptr` must be a valid, non-null pointer to an `AHardwareBuffer` that has had
    /// its reference count incremented (e.g. via `AHardwareBuffer_acquire`), ensuring it remains
    /// valid for the lifetime of this guard.
    pub unsafe fn new(ptr: *mut ndk_sys::AHardwareBuffer) -> Self {
        Self { ptr, locked: false }
    }

    /// Acquires a reference to the hardware buffer and wraps it in a guard.
    ///
    /// # Safety
    ///
    /// `ptr` must be a valid, non-null pointer to an `AHardwareBuffer`.
    pub unsafe fn acquire(ptr: *mut ndk_sys::AHardwareBuffer) -> Self {
        // SAFETY: Caller guarantees `ptr` is valid. `AHardwareBuffer_acquire` increments
        // the reference count, keeping the buffer alive for this guard's lifetime.
        unsafe { ndk_sys::AHardwareBuffer_acquire(ptr) };
        Self { ptr, locked: false }
    }

    /// Locks the hardware buffer, returning a pointer to the mapped memory.
    ///
    /// # Safety
    ///
    /// The caller must ensure that the hardware buffer's memory is safe to access
    /// according to the requested `usage` flags. If `rect` is not null, it must point
    /// to a valid `ARect`.
    pub unsafe fn lock(
        &mut self,
        usage: u64,
        fence: i32,
        rect: *const ndk_sys::ARect,
    ) -> Result<*mut std::ffi::c_void, i32> {
        let mut virtual_address: *mut std::ffi::c_void = std::ptr::null_mut();
        // SAFETY: The safety invariants are upheld by the caller of this unsafe function.
        let res = unsafe {
            ndk_sys::AHardwareBuffer_lock(self.ptr, usage, fence, rect, &mut virtual_address)
        };
        if res == 0 {
            self.locked = true;
            Ok(virtual_address)
        } else {
            Err(res)
        }
    }
}

impl Drop for HardwareBufferGuard {
    fn drop(&mut self) {
        // SAFETY: `self.ptr` is guaranteed to be a valid AHardwareBuffer by the `new` constructor.
        unsafe {
            if self.locked {
                ndk_sys::AHardwareBuffer_unlock(self.ptr, std::ptr::null_mut());
            }
            ndk_sys::AHardwareBuffer_release(self.ptr);
        }
    }
}

#[unsafe(export_name = "Java_co_dmnk_filmic_core_camera_FilmicEngine_bindSurfaceNative")]
pub extern "system" fn java_bind_surface<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    surface: JObject<'local>,
    _matrix: JObject<'local>,
) {
    jni_boundary!(env, (), {
        RAW_ZSL_ACTIVE.store(false, std::sync::atomic::Ordering::Relaxed);
        if surface.is_null() {
            throw_jni_exception!(env, ILLEGAL_ARGUMENT_EXCEPTION, "Surface cannot be null");
            return;
        }
        match env.is_instance_of(&surface, "android/view/Surface") {
            Ok(true) => {}
            _ => {
                if let Err(e) = env.exception_clear() {
                    log::warn!("Failed to clear exception: {:?}", e);
                }
                throw_jni_exception!(
                    env,
                    ILLEGAL_ARGUMENT_EXCEPTION,
                    "Object is not an android/view/Surface"
                );
                return;
            }
        }

        // SAFETY: `surface` is checked for null, and JNI guarantees valid references.
        let win_ptr = unsafe {
            ndk_sys::ANativeWindow_fromSurface(env.get_native_interface(), surface.as_raw())
        };
        let win_guard = vulkan::context::NativeWindowGuard(win_ptr);
        if !win_ptr.is_null() {
            // Prepare Vulkan (Ash) context around the native HardwareBuffer window.
            let old_ctx = match get_vulkan_context().lock() {
                Ok(mut guard) => guard.take(),
                Err(e) => {
                    log::error!("Mutex poisoned: {:?}", e);
                    None
                }
            };
            drop(old_ctx);

            match vulkan::VulkanContext::new(&mut env, win_guard) {
                Ok(context) => match get_vulkan_context().lock() {
                    Ok(mut guard) => {
                        *guard = Some(context);
                    }
                    Err(e) => {
                        throw_jni_exception!(
                            env,
                            RUNTIME_EXCEPTION,
                            format!("Failed to lock Vulkan context: {:?}", e)
                        );
                    }
                },
                Err(e) => {
                    throw_jni_exception!(
                        env,
                        RUNTIME_EXCEPTION,
                        format!("Failed to create Vulkan context: {:?}", e)
                    );
                }
            }
        } else {
            throw_jni_exception!(
                env,
                RUNTIME_EXCEPTION,
                "Failed to get NativeWindow from Surface"
            );
        }
    });
}

#[unsafe(export_name = "Java_co_dmnk_filmic_core_camera_FilmicEngine_unbindSurfaceNative")]
pub extern "system" fn java_unbind_surface<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
) {
    jni_boundary!(env, (), {
        let old_ctx = match get_vulkan_context().lock() {
            Ok(mut guard) => guard.take(),
            Err(e) => {
                throw_jni_exception!(
                    env,
                    RUNTIME_EXCEPTION,
                    format!("Failed to lock Vulkan context: {:?}", e)
                );
                None
            }
        };
        drop(old_ctx);
    });
}

#[unsafe(export_name = "Java_co_dmnk_filmic_core_camera_FilmicEngine_bindEncoderSurfaceNative")]
pub extern "system" fn java_bind_encoder_surface<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    surface: JObject<'local>,
) {
    jni_boundary!(env, (), {
        if surface.is_null() {
            throw_jni_exception!(
                env,
                ILLEGAL_ARGUMENT_EXCEPTION,
                "Encoder surface cannot be null"
            );
            return;
        }
        match env.is_instance_of(&surface, "android/view/Surface") {
            Ok(true) => {}
            _ => {
                if let Err(e) = env.exception_clear() {
                    log::warn!("Failed to clear exception: {:?}", e);
                }
                throw_jni_exception!(
                    env,
                    ILLEGAL_ARGUMENT_EXCEPTION,
                    "Object is not an android/view/Surface"
                );
                return;
            }
        }

        // SAFETY: `surface` is checked for null, and JNI guarantees valid references.
        let win_ptr = unsafe {
            ndk_sys::ANativeWindow_fromSurface(env.get_native_interface(), surface.as_raw())
        };
        let win_guard = vulkan::context::NativeWindowGuard(win_ptr);
        if win_ptr.is_null() {
            throw_jni_exception!(
                env,
                RUNTIME_EXCEPTION,
                "Failed to get NativeWindow from encoder Surface"
            );
            return;
        }

        match get_vulkan_context().lock() {
            Ok(mut guard) => {
                if let Some(ctx) = guard.as_mut() {
                    // SAFETY: `win_ptr` is a valid NativeWindow from the encoder surface.
                    if let Err(e) = unsafe { ctx.bind_encoder_surface(win_guard) } {
                        throw_jni_exception!(
                            env,
                            RUNTIME_EXCEPTION,
                            format!("Failed to bind encoder surface: {:?}", e)
                        );
                    }
                } else {
                    throw_jni_exception!(
                        env,
                        RUNTIME_EXCEPTION,
                        "VulkanContext not initialized. Call bindSurface first."
                    );
                }
            }
            Err(e) => {
                throw_jni_exception!(
                    env,
                    RUNTIME_EXCEPTION,
                    format!("Failed to lock Vulkan context: {:?}", e)
                );
            }
        }
    });
}

#[unsafe(export_name = "Java_co_dmnk_filmic_core_camera_FilmicEngine_unbindEncoderSurfaceNative")]
pub extern "system" fn java_unbind_encoder_surface<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
) {
    jni_boundary!(env, (), {
        match get_vulkan_context().lock() {
            Ok(mut guard) => {
                if let Some(ctx) = guard.as_mut() {
                    ctx.unbind_encoder_surface();
                }
            }
            Err(e) => {
                throw_jni_exception!(
                    env,
                    RUNTIME_EXCEPTION,
                    format!("Failed to lock Vulkan context: {:?}", e)
                );
            }
        }
    });
}

#[unsafe(export_name = "Java_co_dmnk_filmic_core_camera_FilmicEngine_dispatchRawFrameNative")]
pub extern "system" fn java_dispatch_raw_frame<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    buffer: JObject<'local>,
) {
    jni_boundary!(env, (), {
        RAW_ZSL_ACTIVE.store(true, std::sync::atomic::Ordering::Relaxed);
        if buffer.is_null() {
            throw_jni_exception!(env, ILLEGAL_ARGUMENT_EXCEPTION, "Buffer cannot be null");
            return;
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
                return;
            }
        }

        // SAFETY: `buffer` is a valid HardwareBuffer object from Java.
        let ahb_ptr = unsafe {
            ndk_sys::AHardwareBuffer_fromHardwareBuffer(env.get_native_interface(), buffer.as_raw())
        };
        if ahb_ptr.is_null() {
            throw_jni_exception!(env, ILLEGAL_ARGUMENT_EXCEPTION, "Invalid HardwareBuffer");
            return;
        }

        // SAFETY: We verified `ahb_ptr` is not null and comes from a valid JNI object.
        let guard = unsafe { HardwareBufferGuard::acquire(ahb_ptr) };

        let timestamp = match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
            Ok(d) => d.as_secs() * 1_000_000_000 + u64::from(d.subsec_nanos()),
            Err(e) => {
                throw_jni_exception!(
                    env,
                    RUNTIME_EXCEPTION,
                    format!("System time is before UNIX epoch: {}", e)
                );
                return;
            }
        };

        match crate::get_zsl_buffer().lock() {
            Ok(mut buffer) => {
                buffer.push_back(crate::ZslFrame {
                    guard,
                    timestamp_ns: timestamp,
                });

                if buffer.len() > MAX_ZSL_FRAMES {
                    buffer.pop_front();
                }
            }
            Err(e) => {
                throw_jni_exception!(
                    env,
                    RUNTIME_EXCEPTION,
                    format!("Failed to lock ZSL buffer: {:?}", e)
                );
            }
        }
    });
}

#[unsafe(export_name = "Java_co_dmnk_filmic_core_camera_FilmicEngine_dispatchPreviewFrameNative")]
pub extern "system" fn java_dispatch_preview_frame_native<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    buffer: JObject<'local>,
    width: jni::sys::jint,
    height: jni::sys::jint,
) {
    jni_boundary!(env, (), {
        if buffer.is_null() {
            throw_jni_exception!(env, ILLEGAL_ARGUMENT_EXCEPTION, "Buffer cannot be null");
            return;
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
                return;
            }
        }

        if width <= 0 || height <= 0 {
            throw_jni_exception!(
                env,
                ILLEGAL_ARGUMENT_EXCEPTION,
                "Width and height must be strictly positive"
            );
            return;
        }

        // SAFETY: `buffer` is a valid HardwareBuffer object from Java.
        let ahb_ptr = unsafe {
            ndk_sys::AHardwareBuffer_fromHardwareBuffer(env.get_native_interface(), buffer.as_raw())
        };
        if ahb_ptr.is_null() {
            throw_jni_exception!(env, ILLEGAL_ARGUMENT_EXCEPTION, "Invalid HardwareBuffer");
            return;
        }

        // SAFETY: We verified `ahb_ptr` is not null and comes from a valid JNI object.
        let preview_guard = unsafe { HardwareBufferGuard::acquire(ahb_ptr) };

        match get_vulkan_context().lock() {
            Ok(mut ctx_guard) => {
                if let Some(ctx) = ctx_guard.as_mut()
                    && let Err(e) = {
                        // SAFETY: The caller guarantees that `ahb_ptr` is valid.
                        unsafe {
                            ctx.render_preview_frame(preview_guard.ptr, width as u32, height as u32)
                        }
                    }
                {
                    throw_jni_exception!(
                        env,
                        RUNTIME_EXCEPTION,
                        format!("Failed to render preview frame: {}", e)
                    );
                }
            }
            Err(e) => {
                throw_jni_exception!(
                    env,
                    RUNTIME_EXCEPTION,
                    format!("Failed to lock Vulkan context: {:?}", e)
                );
            }
        }

        let timestamp = match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
            Ok(d) => d.as_secs() * 1_000_000_000 + u64::from(d.subsec_nanos()),
            Err(e) => {
                log::error!("Timestamp error: {:?}", e);
                0
            }
        };

        if !RAW_ZSL_ACTIVE.load(std::sync::atomic::Ordering::Relaxed) {
            match crate::get_zsl_buffer().lock() {
                Ok(mut buffer) => {
                    buffer.push_back(crate::ZslFrame {
                        // SAFETY: `ahb_ptr` was verified non-null above and is a valid HardwareBuffer.
                        guard: unsafe { HardwareBufferGuard::acquire(ahb_ptr) },
                        timestamp_ns: timestamp,
                    });

                    if buffer.len() > MAX_ZSL_FRAMES {
                        buffer.pop_front();
                    }
                }
                Err(e) => {
                    let msg = format!("Failed to lock ZSL buffer in preview dispatch: {:?}", e);
                    let msg_c = std::ffi::CString::new(msg).unwrap_or_else(|e| {
                        log::error!("Fallback used due to: {:?}", e);
                        c"Failed to lock ZSL buffer".into()
                    });
                    // SAFETY: CString pointer and static tag are valid for the NDK log call.
                    unsafe {
                        ndk_sys::__android_log_print(
                            ndk_sys::android_LogPriority::ANDROID_LOG_ERROR.0 as _,
                            b"RustFilmic\0".as_ptr() as *const std::ffi::c_char,
                            msg_c.as_ptr(),
                        );
                    }
                }
            }
        }
    });
}

#[unsafe(export_name = "Java_co_dmnk_filmic_core_camera_FilmicEngine_setThermalThrottlingNative")]
pub extern "system" fn java_set_thermal_throttling_native<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    throttled: jni::sys::jboolean,
) {
    jni_boundary!(env, (), {
        match get_vulkan_context().lock() {
            Ok(mut guard) => {
                if let Some(ctx) = guard.as_mut() {
                    ctx.set_thermal_throttling(throttled != 0);
                }
            }
            Err(e) => {
                throw_jni_exception!(
                    env,
                    RUNTIME_EXCEPTION,
                    format!("Failed to lock Vulkan context: {:?}", e)
                );
            }
        }
    });
}

#[unsafe(export_name = "Java_co_dmnk_filmic_core_camera_FilmicEngine_processExternalRawBytesNative")]
pub extern "system" fn java_process_external_raw_bytes_native<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    j_buffer: JObject<'local>,
    width: jni::sys::jint,
    height: jni::sys::jint,
) -> jni::sys::jbyteArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        if j_buffer.is_null() {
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

        let direct_addr = match env.get_direct_buffer_address((&j_buffer).into()) {
            Ok(addr) => addr,
            Err(e) => {
                throw_jni_exception!(
                    env,
                    RUNTIME_EXCEPTION,
                    format!("Failed to get direct buffer address: {}", e)
                );
                return std::ptr::null_mut();
            }
        };

        let capacity = match env.get_direct_buffer_capacity((&j_buffer).into()) {
            Ok(cap) => cap,
            Err(e) => {
                throw_jni_exception!(
                    env,
                    RUNTIME_EXCEPTION,
                    format!("Failed to get direct buffer capacity: {}", e)
                );
                return std::ptr::null_mut();
            }
        };

        // SAFETY: We get the direct buffer address and capacity from JNI.
        // The caller strictly guarantees there is no concurrent mutation of this Java ByteBuffer
        // while we process it. Rust's `from_raw_parts` requires exclusive memory access semantics
        // to avoid UB.
        let slice = unsafe { std::slice::from_raw_parts(direct_addr, capacity) };
        let recipe = get_active_recipe();
        // Because we bypass Android's ImageDecoder, we receive pure .dng bytes from the filesystem!
        // In a full implementation, we use `nef` or `dng` TIFF parsers to extract CFA Bayer bytes here.
        // For processing, we decode to rgb_data and run the pipeline.
        let mut extracted_cfa: &[u8] = slice;
        let mut process_width = width as u32;
        let mut process_height = height as u32;

        let mut cursor = std::io::Cursor::new(slice);
        let mut raw_opt = match rawloader::decode(&mut cursor) {
            Ok(raw) => Some(raw),
            Err(e) => {
                let msg = format!("rawloader failed to decode: {:?}", e);
                let msg_c = std::ffi::CString::new(msg).unwrap_or_else(|e| {
                    log::error!("Fallback: {:?}", e);
                    c"rawloader failed".into()
                });
                // SAFETY: CString pointer and static tag are valid for the NDK log call.
                unsafe {
                    ndk_sys::__android_log_print(
                        ndk_sys::android_LogPriority::ANDROID_LOG_INFO.0 as _,
                        b"RustFilmic\0".as_ptr() as *const std::ffi::c_char,
                        msg_c.as_ptr(),
                    );
                }
                None
            }
        };

        if let Some(raw) = &mut raw_opt {
            process_width = raw.width as u32;
            process_height = raw.height as u32;
            match &mut raw.data {
                rawloader::RawImageData::Integer(data) => {
                    crate::pipeline::raw::normalize_raw_image(
                        raw.width,
                        raw.height,
                        &raw.cfa,
                        &raw.blacklevels,
                        &raw.whitelevels,
                        data,
                    );
                    extracted_cfa = bytemuck::cast_slice(data);
                }
                rawloader::RawImageData::Float(data) => {
                    let msg = format!("rawloader returned Float data (len: {})", data.len());
                    let msg_c = std::ffi::CString::new(msg).unwrap_or_else(|e| {
                        log::error!("Fallback: {:?}", e);
                        c"Float raw data".into()
                    });
                    // SAFETY: CString pointer and static tag are valid for the NDK log call.
                    unsafe {
                        ndk_sys::__android_log_print(
                            ndk_sys::android_LogPriority::ANDROID_LOG_WARN.0 as _,
                            b"RustFilmic\0".as_ptr() as *const std::ffi::c_char,
                            msg_c.as_ptr(),
                        );
                    }
                }
            }
        }

        let output = match crate::pipeline::process_external_raw_bytes_slice(
            extracted_cfa,
            &recipe,
            process_width,
            process_height,
            95, // Default quality
            OutputFormat::Jpeg,
        ) {
            Ok(data) => data,
            Err(e) => {
                throw_jni_exception!(
                    env,
                    RUNTIME_EXCEPTION,
                    format!("Failed to process raw bytes: {}", e)
                );
                return std::ptr::null_mut();
            }
        };
        let jpeg_data = match output.jpeg {
            Some(data) => data,
            None => {
                throw_jni_exception!(env, RUNTIME_EXCEPTION, "JPEG output missing from pipeline");
                return std::ptr::null_mut();
            }
        };

        match env.byte_array_from_slice(&jpeg_data) {
            Ok(byte_array) => byte_array.into_raw(),
            Err(e) => {
                throw_jni_exception!(
                    env,
                    RUNTIME_EXCEPTION,
                    format!("Failed to create byte array: {}", e)
                );
                std::ptr::null_mut()
            }
        }
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_core_camera_FilmicEngine_captureRetroactiveFrameNative")]
pub extern "system" fn java_capture_retroactive_frame<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    timestamp_ns: jni::sys::jlong,
) -> jni::sys::jbyteArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        if timestamp_ns < 0 {
            throw_jni_exception!(
                env,
                ILLEGAL_ARGUMENT_EXCEPTION,
                "timestamp_ns must not be negative"
            );
            return std::ptr::null_mut();
        }

        let frame = match crate::get_zsl_buffer().lock() {
            Ok(mut buffer) => {
                if buffer.is_empty() {
                    None
                } else {
                    let target_ts = timestamp_ns as u64;
                    let mut closest_idx = 0;
                    let mut min_diff = u64::MAX;
                    for (i, f) in buffer.iter().enumerate() {
                        let diff = f.timestamp_ns.abs_diff(target_ts);
                        if diff < min_diff {
                            min_diff = diff;
                            closest_idx = i;
                        }
                    }
                    buffer.remove(closest_idx)
                }
            }
            Err(e) => {
                throw_jni_exception!(
                    env,
                    RUNTIME_EXCEPTION,
                    format!("Failed to lock ZSL buffer: {:?}", e)
                );
                return std::ptr::null_mut();
            }
        };

        if let Some(mut zsl_frame) = frame {
            // SAFETY: The ZSL frame's guard holds a valid, acquired AHardwareBuffer.
            // We pass null rect to map the entire buffer. The fence value -1 means no fence.
            match unsafe {
                zsl_frame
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
                    // SAFETY: `zsl_frame.guard.ptr` is a valid AHardwareBuffer.
                    unsafe {
                        ndk_sys::AHardwareBuffer_describe(zsl_frame.guard.ptr, &mut description);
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
                    // SAFETY: We locked the buffer successfully and got its size from the description.
                    let slice =
                        unsafe { std::slice::from_raw_parts(virtual_address as *const u8, size) };

                    let recipe = get_active_recipe();
                    let recipe_clone = recipe.clone();

                    // Try to reuse the active VulkanContext
                    let mut processed_bytes = None;
                    if let Ok(mut guard) = get_vulkan_context().lock() {
                        if let Some(ctx) = guard.as_mut() {
                            match ctx.process_offline_capture(
                                slice,
                                description.width,
                                description.height,
                                &recipe_clone,
                                95,
                            ) {
                                Ok(jpeg) => {
                                    processed_bytes = Some(jpeg);
                                }
                                Err(e) => {
                                    let msg = format!(
                                        "Active context capture failed: {}. Falling back.",
                                        e
                                    );
                                    let msg_c = std::ffi::CString::new(msg).unwrap_or_else(|e| {
                                        log::error!("Fallback used due to: {:?}", e);
                                        c"Fallback capture".into()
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
                                slice,
                                &recipe_clone,
                                description.width,
                                description.height,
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
                                        format!("Failed to process raw bytes: {}", e)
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
        }

        std::ptr::null_mut()
    })
}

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
