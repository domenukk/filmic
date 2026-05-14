#![cfg(target_os = "android")]
#![warn(clippy::undocumented_unsafe_blocks)]

use std::sync::{Mutex, OnceLock};

use jni::{
    JNIEnv,
    objects::{JByteArray, JClass, JObject},
};

use crate::{pipeline::formats::OutputFormat, recipe::get_active_recipe, vulkan};

const MAX_ZSL_FRAMES: usize = 10;
#[allow(dead_code)]
static RAW_ZSL_ACTIVE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

const ILLEGAL_ARGUMENT_EXCEPTION: &str = "java/lang/IllegalArgumentException";
const RUNTIME_EXCEPTION: &str = "java/lang/RuntimeException";
fn bytes_per_pixel(format: u32) -> usize {
    use ndk_sys::AHardwareBuffer_Format;
    match format {
        f if f == AHardwareBuffer_Format::AHARDWAREBUFFER_FORMAT_R8G8B8A8_UNORM.0
            || f == AHardwareBuffer_Format::AHARDWAREBUFFER_FORMAT_R8G8B8X8_UNORM.0 =>
        {
            4
        }
        f if f == AHardwareBuffer_Format::AHARDWAREBUFFER_FORMAT_R8G8B8_UNORM.0 => 3,
        f if f == AHardwareBuffer_Format::AHARDWAREBUFFER_FORMAT_R5G6B5_UNORM.0 => 2,
        f if f == AHardwareBuffer_Format::AHARDWAREBUFFER_FORMAT_R16G16B16A16_FLOAT.0 => 8,
        f if f == AHardwareBuffer_Format::AHARDWAREBUFFER_FORMAT_BLOB.0 => 1,
        _ => 4, // Default fallback
    }
}
const AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN: u64 =
    ndk_sys::AHardwareBuffer_UsageFlags::AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN.0;

static VULKAN_CONTEXT: OnceLock<Mutex<Option<vulkan::VulkanContext>>> = OnceLock::new();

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
    matrix: JObject<'local>,
) {
    RAW_ZSL_ACTIVE.store(false, std::sync::atomic::Ordering::Relaxed);
    if surface.is_null() {
        env.throw_new(ILLEGAL_ARGUMENT_EXCEPTION, "Surface cannot be null")
            .unwrap();
        return;
    }

    // SAFETY: `surface` is checked for null, and JNI guarantees valid references.
    let win_ptr =
        unsafe { ndk_sys::ANativeWindow_fromSurface(env.get_native_interface(), surface.as_raw()) };
    if !win_ptr.is_null() {
        // Prepare Vulkan (Ash) context around the native HardwareBuffer window.
        let matrix_array = jni::objects::JFloatArray::from(matrix);
        let mut matrix_floats = vec![0.0f32; 16];
        if let Err(e) = env.get_float_array_region(&matrix_array, 0, &mut matrix_floats) {
            env.throw_new(
                RUNTIME_EXCEPTION,
                format!("Failed to get float array region: {:?}", e),
            )
            .unwrap();
            return;
        }

        match vulkan::VulkanContext::new(&mut env, win_ptr, matrix_floats) {
            Ok(context) => match get_vulkan_context().lock() {
                Ok(mut guard) => {
                    *guard = Some(context);
                }
                Err(e) => {
                    env.throw_new(
                        RUNTIME_EXCEPTION,
                        format!("Failed to lock Vulkan context: {:?}", e),
                    )
                    .unwrap();
                }
            },
            Err(e) => {
                env.throw_new(
                    RUNTIME_EXCEPTION,
                    format!("Failed to create Vulkan context: {:?}", e),
                )
                .unwrap();
            }
        }
    } else {
        env.throw_new(RUNTIME_EXCEPTION, "Failed to get NativeWindow from Surface")
            .unwrap();
    }
}

#[unsafe(export_name = "Java_co_dmnk_filmic_core_camera_FilmicEngine_bindEncoderSurfaceNative")]
pub extern "system" fn java_bind_encoder_surface<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    surface: JObject<'local>,
) {
    if surface.is_null() {
        env.throw_new(ILLEGAL_ARGUMENT_EXCEPTION, "Encoder surface cannot be null")
            .unwrap();
        return;
    }

    // SAFETY: `surface` is checked for null, and JNI guarantees valid references.
    let win_ptr =
        unsafe { ndk_sys::ANativeWindow_fromSurface(env.get_native_interface(), surface.as_raw()) };
    if win_ptr.is_null() {
        env.throw_new(
            RUNTIME_EXCEPTION,
            "Failed to get NativeWindow from encoder Surface",
        )
        .unwrap();
        return;
    }

    match get_vulkan_context().lock() {
        Ok(mut guard) => {
            if let Some(ctx) = guard.as_mut() {
                // SAFETY: `win_ptr` is a valid NativeWindow from the encoder surface.
                if let Err(e) = unsafe { ctx.bind_encoder_surface(win_ptr) } {
                    env.throw_new(
                        RUNTIME_EXCEPTION,
                        format!("Failed to bind encoder surface: {:?}", e),
                    )
                    .unwrap();
                }
            } else {
                env.throw_new(
                    RUNTIME_EXCEPTION,
                    "VulkanContext not initialized. Call bindSurface first.",
                )
                .unwrap();
            }
        }
        Err(e) => {
            env.throw_new(
                RUNTIME_EXCEPTION,
                format!("Failed to lock Vulkan context: {:?}", e),
            )
            .unwrap();
        }
    }
}

#[unsafe(export_name = "Java_co_dmnk_filmic_core_camera_FilmicEngine_unbindEncoderSurfaceNative")]
pub extern "system" fn java_unbind_encoder_surface<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
) {
    match get_vulkan_context().lock() {
        Ok(mut guard) => {
            if let Some(ctx) = guard.as_mut() {
                ctx.unbind_encoder_surface();
            }
        }
        Err(e) => {
            env.throw_new(
                RUNTIME_EXCEPTION,
                format!("Failed to lock Vulkan context: {:?}", e),
            )
            .unwrap();
        }
    }
}

#[unsafe(export_name = "Java_co_dmnk_filmic_core_camera_FilmicEngine_dispatchRawFrameNative")]
pub extern "system" fn java_dispatch_raw_frame<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    buffer: JObject<'local>,
) {
    RAW_ZSL_ACTIVE.store(true, std::sync::atomic::Ordering::Relaxed);
    if buffer.is_null() {
        env.throw_new(ILLEGAL_ARGUMENT_EXCEPTION, "Buffer cannot be null")
            .unwrap();
        return;
    }

    // SAFETY: `buffer` is a valid HardwareBuffer object from Java.
    let ahb_ptr = unsafe {
        ndk_sys::AHardwareBuffer_fromHardwareBuffer(env.get_native_interface(), buffer.as_raw())
    };
    if ahb_ptr.is_null() {
        env.throw_new(ILLEGAL_ARGUMENT_EXCEPTION, "Invalid HardwareBuffer")
            .unwrap();
        return;
    }

    // SAFETY: We verified `ahb_ptr` is not null and comes from a valid JNI object.
    unsafe {
        ndk_sys::AHardwareBuffer_acquire(ahb_ptr);
    }

    let timestamp = match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => d.as_nanos() as u64,
        Err(e) => {
            env.throw_new(
                RUNTIME_EXCEPTION,
                format!("System time is before UNIX epoch: {}", e),
            )
            .unwrap();
            return;
        }
    };

    match crate::get_zsl_buffer().lock() {
        Ok(mut buffer) => {
            buffer.push_back(crate::ZslFrame {
                ptr: ahb_ptr,
                timestamp_ns: timestamp,
            });

            if buffer.len() > MAX_ZSL_FRAMES
                && let Some(old_frame) = buffer.pop_front()
            {
                // SAFETY: `old_frame.ptr` is a valid acquired AHardwareBuffer.
                unsafe {
                    ndk_sys::AHardwareBuffer_release(old_frame.ptr);
                }
            }
        }
        Err(e) => {
            // SAFETY: Release the acquired reference on failure.
            unsafe {
                ndk_sys::AHardwareBuffer_release(ahb_ptr);
            }
            env.throw_new(
                RUNTIME_EXCEPTION,
                format!("Failed to lock ZSL buffer: {:?}", e),
            )
            .unwrap();
        }
    }
}

#[unsafe(export_name = "Java_co_dmnk_filmic_core_camera_FilmicEngine_dispatchPreviewFrameNative")]
pub extern "system" fn java_dispatch_preview_frame_native<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    buffer: JObject<'local>,
    width: jni::sys::jint,
    height: jni::sys::jint,
) {
    if buffer.is_null() {
        env.throw_new(ILLEGAL_ARGUMENT_EXCEPTION, "Buffer cannot be null")
            .unwrap();
        return;
    }

    // SAFETY: `buffer` is a valid HardwareBuffer object from Java.
    let ahb_ptr = unsafe {
        ndk_sys::AHardwareBuffer_fromHardwareBuffer(env.get_native_interface(), buffer.as_raw())
    };
    if ahb_ptr.is_null() {
        env.throw_new(ILLEGAL_ARGUMENT_EXCEPTION, "Invalid HardwareBuffer")
            .unwrap();
        return;
    }

    // SAFETY: We verified `ahb_ptr` is not null and comes from a valid JNI object.
    unsafe {
        ndk_sys::AHardwareBuffer_acquire(ahb_ptr);
    }

    match get_vulkan_context().lock() {
        Ok(mut guard) => {
            if let Some(ctx) = guard.as_mut()
                && let Err(e) = {
                    // SAFETY: The caller guarantees that `ahb_ptr` is valid.
                    unsafe { ctx.render_preview_frame(ahb_ptr, width as u32, height as u32) }
                }
            {
                env.throw_new(
                    RUNTIME_EXCEPTION,
                    format!("Failed to render preview frame: {}", e),
                )
                .unwrap();
            }
        }
        Err(e) => {
            env.throw_new(
                RUNTIME_EXCEPTION,
                format!("Failed to lock Vulkan context: {:?}", e),
            )
            .unwrap();
        }
    }

    let timestamp = match std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => d.as_nanos() as u64,
        Err(_) => 0,
    };

    if !RAW_ZSL_ACTIVE.load(std::sync::atomic::Ordering::Relaxed) {
        match crate::get_zsl_buffer().lock() {
            Ok(mut buffer) => {
                unsafe { ndk_sys::AHardwareBuffer_acquire(ahb_ptr) };
                buffer.push_back(crate::ZslFrame {
                    ptr: ahb_ptr,
                    timestamp_ns: timestamp,
                });

                if buffer.len() > MAX_ZSL_FRAMES
                    && let Some(old_frame) = buffer.pop_front()
                {
                    unsafe {
                        ndk_sys::AHardwareBuffer_release(old_frame.ptr);
                    }
                }
            }
            Err(e) => unsafe {
                ndk_sys::__android_log_print(
                    6,
                    std::ffi::CString::new("RustFilmic").unwrap().as_ptr(),
                    std::ffi::CString::new(format!(
                        "Failed to lock ZSL buffer in preview dispatch: {:?}",
                        e
                    ))
                    .unwrap()
                    .as_ptr(),
                );
            },
        }
    }

    // SAFETY: We are releasing the acquire reference we just created above.
    unsafe {
        ndk_sys::AHardwareBuffer_release(ahb_ptr);
    }
}

#[unsafe(export_name = "Java_co_dmnk_filmic_core_camera_FilmicEngine_setThermalThrottlingNative")]
pub extern "system" fn java_set_thermal_throttling_native<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    throttled: jni::sys::jboolean,
) {
    match get_vulkan_context().lock() {
        Ok(mut guard) => {
            if let Some(ctx) = guard.as_mut() {
                ctx.set_thermal_throttling(throttled != 0);
            }
        }
        Err(e) => {
            env.throw_new(
                RUNTIME_EXCEPTION,
                format!("Failed to lock Vulkan context: {:?}", e),
            )
            .unwrap();
        }
    }
}

#[unsafe(export_name = "Java_co_dmnk_filmic_core_camera_FilmicEngine_updateRecipeNative")]
pub extern "system" fn java_update_recipe_native<'local>(
    mut env: JNIEnv<'local>,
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
    face_priority_weight: f32,
    vignette_amount: f32,
    hdr_intensity: f32,
    curves_midpoint: f32,
    light_leak_intensity: f32,
    halation_amount: f32,
    grain_amount: f32,
    grain_roughness: f32,
    grain_color_correlation: f32,
    iso: jni::sys::jint,
    exposure_compensation: f32,
    peaking_sensitivity: f32,
    peaking_color: jni::sys::jint,
    zebra_stripes_enabled: jni::sys::jboolean,
    log_mode: jni::sys::jboolean,
    tonemap_mode: jni::sys::jint,
    color_matrix: JObject<'local>,
) {
    if temperature <= 0.0 {
        env.throw_new(
            ILLEGAL_ARGUMENT_EXCEPTION,
            "Temperature must be strictly positive",
        )
        .unwrap();
        return;
    }
    if iso <= 0 {
        env.throw_new(ILLEGAL_ARGUMENT_EXCEPTION, "ISO must be strictly positive")
            .unwrap();
        return;
    }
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
    recipe.face_priority_weight = face_priority_weight;
    recipe.vignette_amount = vignette_amount;
    recipe.hdr_intensity = hdr_intensity;
    recipe.curves_midpoint = curves_midpoint;
    recipe.light_leak_intensity = light_leak_intensity;
    recipe.halation_amount = halation_amount;
    recipe.grain_amount = grain_amount;
    recipe.grain_roughness = grain_roughness;
    recipe.grain_color_correlation = grain_color_correlation;
    recipe.iso = iso as u32;
    recipe.exposure_compensation = exposure_compensation;
    recipe.peaking_sensitivity = peaking_sensitivity;
    recipe.peaking_color = peaking_color;
    recipe.zebra_stripes_enabled = zebra_stripes_enabled != 0;
    recipe.log_mode = log_mode != 0;
    recipe.tonemap_mode = tonemap_mode;

    // Parse color matrix from FloatArray
    if !color_matrix.is_null() {
        let matrix_array = jni::objects::JFloatArray::from(color_matrix);
        let mut matrix_floats = [0.0f32; 16];
        if let Err(e) = env.get_float_array_region(&matrix_array, 0, &mut matrix_floats) {
            env.throw_new(
                RUNTIME_EXCEPTION,
                format!("Failed to read color matrix: {:?}", e),
            )
            .unwrap();
            return;
        }
        recipe.color_matrix = matrix_floats;
    }
}

#[unsafe(export_name = "Java_co_dmnk_filmic_core_camera_FilmicEngine_loadLutNative")]
pub extern "system" fn java_load_lut_native<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    j_bytes: JByteArray<'local>,
) {
    if j_bytes.is_null() {
        env.throw_new(ILLEGAL_ARGUMENT_EXCEPTION, "LUT bytes cannot be null")
            .unwrap();
        return;
    }

    match env.convert_byte_array(j_bytes) {
        Ok(elements) => {
            crate::load_lut(elements);
        }
        Err(e) => {
            env.throw_new(
                RUNTIME_EXCEPTION,
                format!("Failed to read LUT bytes: {}", e),
            )
            .unwrap();
        }
    }
}

#[unsafe(export_name = "Java_co_dmnk_filmic_core_camera_FilmicEngine_processExternalRawBytesNative")]
pub extern "system" fn java_process_external_raw_bytes_native<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    j_buffer: JObject<'local>,
    width: jni::sys::jint,
    height: jni::sys::jint,
) -> jni::sys::jbyteArray {
    if j_buffer.is_null() {
        env.throw_new(ILLEGAL_ARGUMENT_EXCEPTION, "Buffer cannot be null")
            .unwrap();
        return std::ptr::null_mut();
    }
    if width <= 0 || height <= 0 {
        env.throw_new(
            ILLEGAL_ARGUMENT_EXCEPTION,
            "Width and height must be strictly positive",
        )
        .unwrap();
        return std::ptr::null_mut();
    }

    let direct_addr = match env.get_direct_buffer_address((&j_buffer).into()) {
        Ok(addr) => addr,
        Err(e) => {
            env.throw_new(
                RUNTIME_EXCEPTION,
                format!("Failed to get direct buffer address: {}", e),
            )
            .unwrap();
            return std::ptr::null_mut();
        }
    };

    let capacity = match env.get_direct_buffer_capacity((&j_buffer).into()) {
        Ok(cap) => cap,
        Err(e) => {
            env.throw_new(
                RUNTIME_EXCEPTION,
                format!("Failed to get direct buffer capacity: {}", e),
            )
            .unwrap();
            return std::ptr::null_mut();
        }
    };

    // SAFETY: We get the direct buffer address and capacity from JNI, which guarantees they are valid for the slice.
    let slice = unsafe { std::slice::from_raw_parts(direct_addr, capacity) };
    let recipe = get_active_recipe();
    // Because we bypass Android's ImageDecoder, we receive pure .dng bytes from the filesystem!
    // In a full implementation, we use `nef` or `dng` TIFF parsers to extract CFA Bayer bytes here.
    // For processing, we decode to rgb_data and run the pipeline.
    let mut extracted_cfa: &[u8] = slice;
    let mut process_width = width as u32;
    let mut process_height = height as u32;

    let mut cursor = std::io::Cursor::new(slice);
    let raw_opt = match rawloader::decode(&mut cursor) {
        Ok(raw) => Some(raw),
        Err(e) => {
            unsafe {
                ndk_sys::__android_log_print(
                    4,
                    std::ffi::CString::new("RustFilmic").unwrap().as_ptr(),
                    std::ffi::CString::new(format!("rawloader failed to decode: {:?}", e))
                        .unwrap()
                        .as_ptr(),
                );
            }
            None
        }
    };

    if let Some(raw) = &raw_opt {
        process_width = raw.width as u32;
        process_height = raw.height as u32;
        if let rawloader::RawImageData::Integer(data) = &raw.data {
            extracted_cfa =
                // SAFETY: The capacity is guaranteed by rawloader returning a valid Vec<u16>, and casting to u8 pointer is safe since we just read bytes.
                unsafe { std::slice::from_raw_parts(data.as_ptr() as *const u8, data.len() * 2) };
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
            env.throw_new(
                RUNTIME_EXCEPTION,
                format!("Failed to process raw bytes: {}", e),
            )
            .unwrap();
            return std::ptr::null_mut();
        }
    };
    let jpeg_data = output.jpeg.unwrap();

    match env.byte_array_from_slice(&jpeg_data) {
        Ok(byte_array) => byte_array.into_raw(),
        Err(e) => {
            env.throw_new(
                RUNTIME_EXCEPTION,
                format!("Failed to create byte array: {}", e),
            )
            .unwrap();
            std::ptr::null_mut()
        }
    }
}

#[unsafe(export_name = "Java_co_dmnk_filmic_core_camera_FilmicEngine_exportDngNative")]
pub extern "system" fn java_export_dng_native<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    j_raw_data: JByteArray<'local>,
    width: jni::sys::jint,
    height: jni::sys::jint,
) -> jni::sys::jbyteArray {
    if j_raw_data.is_null() {
        env.throw_new(ILLEGAL_ARGUMENT_EXCEPTION, "Raw data cannot be null")
            .unwrap();
        return std::ptr::null_mut();
    }

    let raw_data = match env.convert_byte_array(j_raw_data) {
        Ok(b) => b,
        Err(e) => {
            env.throw_new(RUNTIME_EXCEPTION, format!("Failed to get raw data: {}", e))
                .unwrap();
            return std::ptr::null_mut();
        }
    };

    let mut dng_bytes = Vec::new();
    let cursor = std::io::Cursor::new(&mut dng_bytes);

    if let Err(e) = crate::pipeline::raw::export_dng(cursor, &raw_data, width as u32, height as u32)
    {
        env.throw_new(RUNTIME_EXCEPTION, format!("Failed to export DNG: {}", e))
            .unwrap();
        return std::ptr::null_mut();
    }

    match env.byte_array_from_slice(&dng_bytes) {
        Ok(byte_array) => byte_array.into_raw(),
        Err(e) => {
            env.throw_new(
                RUNTIME_EXCEPTION,
                format!("Failed to create byte array: {}", e),
            )
            .unwrap();
            std::ptr::null_mut()
        }
    }
}

#[unsafe(export_name = "Java_co_dmnk_filmic_core_camera_FilmicEngine_captureRetroactiveFrameNative")]
pub extern "system" fn java_capture_retroactive_frame<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
) -> jni::sys::jbyteArray {
    let frame = match crate::get_zsl_buffer().lock() {
        Ok(mut buffer) => buffer.pop_back(),
        Err(e) => {
            env.throw_new(
                RUNTIME_EXCEPTION,
                format!("Failed to lock ZSL buffer: {:?}", e),
            )
            .unwrap();
            return std::ptr::null_mut();
        }
    };

    if let Some(zsl_frame) = frame {
        let mut virtual_address: *mut std::ffi::c_void = std::ptr::null_mut();

        // SAFETY: `zsl_frame.ptr` is a valid, acquired AHardwareBuffer. `virtual_address` is correctly passed.
        let lock_result = unsafe {
            ndk_sys::AHardwareBuffer_lock(
                zsl_frame.ptr,
                AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN,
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
            // SAFETY: `zsl_frame.ptr` is a valid AHardwareBuffer.
            unsafe {
                ndk_sys::AHardwareBuffer_describe(zsl_frame.ptr, &mut description);
            }

            let bpp = bytes_per_pixel(description.format);
            let size = (description.stride * description.height * bpp as u32) as usize;
            // SAFETY: We locked the buffer successfully and got its size from the description.
            let slice = unsafe { std::slice::from_raw_parts(virtual_address as *const u8, size) };

            let recipe = get_active_recipe();
            let jpeg_data = match crate::pipeline::process_external_raw_bytes_slice(
                slice,
                &recipe,
                description.width,
                description.height,
                95, // Default quality
                crate::pipeline::formats::OutputFormat::Jpeg,
            ) {
                Ok(data) => data,
                Err(e) => {
                    // SAFETY: We must unlock and release the buffer even on failure.
                    unsafe {
                        ndk_sys::AHardwareBuffer_unlock(zsl_frame.ptr, std::ptr::null_mut());
                        ndk_sys::AHardwareBuffer_release(zsl_frame.ptr);
                    }
                    env.throw_new(
                        RUNTIME_EXCEPTION,
                        format!("Failed to process raw bytes: {}", e),
                    )
                    .unwrap();
                    return std::ptr::null_mut();
                }
            };

            // SAFETY: The buffer was successfully locked, so we unlock it. We then release our acquire reference.
            unsafe {
                ndk_sys::AHardwareBuffer_unlock(zsl_frame.ptr, std::ptr::null_mut());
                ndk_sys::AHardwareBuffer_release(zsl_frame.ptr);
            }

            let jpeg_bytes = jpeg_data.jpeg.expect("JPEG output missing");
            match env.byte_array_from_slice(&jpeg_bytes) {
                Ok(byte_array) => {
                    return byte_array.into_raw();
                }
                Err(e) => {
                    env.throw_new(
                        RUNTIME_EXCEPTION,
                        format!("Failed to create byte array: {}", e),
                    )
                    .unwrap();
                    return std::ptr::null_mut();
                }
            }
        } else {
            // SAFETY: We release our acquire reference since the lock failed.
            unsafe {
                ndk_sys::AHardwareBuffer_release(zsl_frame.ptr);
            }
            env.throw_new(RUNTIME_EXCEPTION, "Failed to lock HardwareBuffer")
                .unwrap();
        }
    }

    std::ptr::null_mut()
}

#[unsafe(export_name = "Java_co_dmnk_filmic_core_camera_FilmicEngine_captureHiResBurstNative")]
pub extern "system" fn java_capture_hi_res_burst_native<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    count: jni::sys::jint,
) -> jni::sys::jbyteArray {
    if count <= 0 {
        env.throw_new(
            ILLEGAL_ARGUMENT_EXCEPTION,
            "Burst count must be strictly positive",
        )
        .unwrap();
        return std::ptr::null_mut();
    }

    let frames = crate::pop_burst_frames(count as usize);
    if frames.is_empty() {
        return std::ptr::null_mut();
    }

    let mut guards = Vec::with_capacity(frames.len());
    let mut slices = Vec::with_capacity(frames.len());
    let mut width = 0;
    let mut height = 0;

    for frame in frames {
        // SAFETY: The burst frame pointers are valid, acquired AHardwareBuffers from the ZSL queue.
        let mut guard = unsafe { HardwareBufferGuard::new(frame.ptr) };

        // SAFETY: We pass a null rect to map the entire buffer safely.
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
                width = description.width;
                height = description.height;

                let bpp = bytes_per_pixel(description.format);
                let size = (description.stride * description.height * bpp as u32) as usize;
                // SAFETY: We locked the buffer successfully and got its size from the description.
                let slice =
                    unsafe { std::slice::from_raw_parts(virtual_address as *const u8, size) };
                slices.push(slice);
                guards.push(guard);
            }
            Err(e) => {
                env.throw_new(
                    RUNTIME_EXCEPTION,
                    format!("Failed to lock HardwareBuffer: {}", e),
                )
                .unwrap();
                return std::ptr::null_mut();
            }
        }
    }

    let mut result_ptr = std::ptr::null_mut();

    if !slices.is_empty() {
        let recipe = get_active_recipe();
        let jpeg_data = match crate::pipeline::process_burst_internal(slices, &recipe, width, height, 95, crate::pipeline::formats::OutputFormat::Jpeg) // Default quality
            {
                Ok(data) => data,
                Err(e) => {
                    env.throw_new(RUNTIME_EXCEPTION, format!("Failed to process burst: {}", e))
                        .unwrap();
                    return std::ptr::null_mut();
                }
            };

        let jpeg_bytes = jpeg_data.jpeg.expect("JPEG output missing");
        match env.byte_array_from_slice(&jpeg_bytes) {
            Ok(byte_array) => {
                result_ptr = byte_array.into_raw();
            }
            Err(e) => {
                env.throw_new(
                    RUNTIME_EXCEPTION,
                    format!("Failed to create byte array: {}", e),
                )
                .unwrap();
            }
        }
    }

    result_ptr
}
