//! Android JNI entrypoints bridging Flutter's `SurfaceProducer` `Surface` and Camera2
//! `AHardwareBuffer` frames to [`crate::vulkan::VulkanContext`] for zero-copy graded live preview.

use jni::{
    objects::{JClass, JObject},
    sys::{JNI_FALSE, JNI_TRUE, jboolean, jfloat, jint, jlong},
};

use crate::{
    jni::jni_boundary,
    vulkan::{
        VulkanContext,
        context::NativeWindowGuard,
        preview::{PreviewFrameTransform, PreviewRenderOutcome, ahb_dl},
    },
};

const NO_VULKAN_SURFACE_HANDLE: jlong = 0;
const RENDER_OUTCOME_FAILED: jint = -1;
const RENDER_OUTCOME_SKIPPED: jint = 0;
const RENDER_OUTCOME_SLOT_BASE: jint = 1;

fn context_into_handle(ctx: VulkanContext) -> jlong {
    let raw = Box::into_raw(Box::new(ctx));
    let addr_bits = raw.expose_provenance().cast_signed();
    if let Ok(handle) = jlong::try_from(addr_bits) {
        handle
    } else {
        // SAFETY: `raw` was produced by `Box::into_raw` above and never handed to Java.
        drop(unsafe { Box::from_raw(raw) });
        NO_VULKAN_SURFACE_HANDLE
    }
}

fn handle_to_context_ptr(handle: jlong) -> Option<*mut VulkanContext> {
    if handle == NO_VULKAN_SURFACE_HANDLE {
        return None;
    }
    let Ok(addr_signed) = isize::try_from(handle) else {
        return None;
    };
    let addr = addr_signed.cast_unsigned();
    let ptr = std::ptr::with_exposed_provenance_mut::<VulkanContext>(addr);
    if ptr.is_null() || !ptr.is_aligned() {
        return None;
    }
    Some(ptr)
}

/// Initializes a [`VulkanContext`] bound to an Android `Surface` (typically from Flutter's
/// `TextureRegistry.SurfaceProducer`) and returns an opaque native handle, or `0` on failure.
#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_initVulkanPreviewSurfaceNative")]
#[must_use]
pub extern "system" fn java_init_vulkan_preview_surface<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    surface: JObject<'local>,
) -> jlong {
    jni_boundary!(env, NO_VULKAN_SURFACE_HANDLE, {
        if surface.is_null() {
            log::warn!("FilmicVulkanPreview: initVulkanPreviewSurface called with null Surface");
            return NO_VULKAN_SURFACE_HANDLE;
        }
        if !ahb_dl::is_available() {
            return NO_VULKAN_SURFACE_HANDLE;
        }
        // SAFETY: `env` is a valid JNI interface pointer and `surface` is a non-null Java `Surface`
        // reference; `ANativeWindow_fromSurface` acquires a native window reference owned by
        // `NativeWindowGuard`.
        let window = unsafe {
            ndk_sys::ANativeWindow_fromSurface(env.get_raw().cast(), surface.as_raw().cast())
        };
        if window.is_null() {
            log::warn!("FilmicVulkanPreview: ANativeWindow_fromSurface returned null");
            return NO_VULKAN_SURFACE_HANDLE;
        }
        let ctx = match VulkanContext::new(NativeWindowGuard(window)) {
            Ok(ctx) => ctx,
            Err(err) => {
                log::warn!("FilmicVulkanPreview: VulkanContext::new failed: {err}");
                return NO_VULKAN_SURFACE_HANDLE;
            }
        };
        if !ctx.has_preview_pipeline() {
            log::warn!(
                "FilmicVulkanPreview: VulkanContext created without PreviewPipeline; rejecting handle"
            );
            drop(ctx);
            return NO_VULKAN_SURFACE_HANDLE;
        }
        context_into_handle(ctx)
    })
}

fn render_vulkan_preview_slot_impl<'local>(
    env: &jni::Env<'local>,
    handle: jlong,
    hardware_buffer: &JObject<'local>,
    transform: PreviewFrameTransform,
    thermal_throttled: bool,
) -> jint {
    if hardware_buffer.is_null() {
        return RENDER_OUTCOME_FAILED;
    }
    let Some(ctx_ptr) = handle_to_context_ptr(handle) else {
        return RENDER_OUTCOME_FAILED;
    };
    // SAFETY: `env` is valid and `hardware_buffer` is a non-null Java `HardwareBuffer` kept open
    // by the Kotlin caller across this synchronous JNI call (and across the returned GPU slot).
    let ahb_ptr = unsafe { ahb_dl::from_hardware_buffer(env.get_raw(), hardware_buffer.as_raw()) };
    let Some(ahb_ptr) = ahb_ptr else {
        log::warn!("FilmicVulkanPreview: AHardwareBuffer_fromHardwareBuffer unavailable or null");
        return RENDER_OUTCOME_FAILED;
    };
    // SAFETY: `ctx_ptr` is non-null, aligned, and serialized under `FilmicVulkanPreviewSink.lock`.
    let ctx = unsafe { &mut *ctx_ptr };
    // SAFETY: `ahb_ptr` is non-null and valid across submission.
    match unsafe { ctx.render_preview_frame_with_transform(ahb_ptr, transform, thermal_throttled) }
    {
        Ok(PreviewRenderOutcome::Submitted { slot }) => {
            RENDER_OUTCOME_SLOT_BASE.saturating_add(jint::try_from(slot).unwrap_or(0))
        }
        Ok(PreviewRenderOutcome::Skipped) => RENDER_OUTCOME_SKIPPED,
        Err(err) => {
            log::warn!("FilmicVulkanPreview: render_preview_frame_with_transform failed: {err}");
            RENDER_OUTCOME_FAILED
        }
    }
}

/// Grades and presents an Android `HardwareBuffer` frame onto `handle` with sensor orientation,
/// selfie mirror, zoom crop, and thermal-throttle state, returning `1 + slot` when submitted to
/// GPU in-flight `slot` (`in_flight_fences[slot]` for the previous frame on `slot` having
/// signaled), `0` when skipped without GPU submit, or `-1` on failure.
#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_renderVulkanPreviewHardwareBufferSlotNative")]
#[must_use]
pub extern "system" fn java_render_vulkan_preview_hardware_buffer_slot<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    hardware_buffer: JObject<'local>,
    sensor_orientation_degrees: jint,
    mirror_horizontal: jboolean,
    crop_factor: jfloat,
    thermal_throttled: jboolean,
) -> jint {
    jni_boundary!(env, RENDER_OUTCOME_FAILED, {
        let transform = PreviewFrameTransform {
            sensor_orientation_degrees,
            mirror_horizontal: mirror_horizontal != JNI_FALSE,
            crop_factor,
        };
        render_vulkan_preview_slot_impl(
            env,
            handle,
            &hardware_buffer,
            transform,
            thermal_throttled != JNI_FALSE,
        )
    })
}

/// Waits for all in-flight preview submissions on `handle` to complete and clears cached
/// `AHardwareBuffer` imports before a Camera2 `ImageReader` closes.
#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_flushVulkanPreviewInputsNative")]
pub extern "system" fn java_flush_vulkan_preview_inputs<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
) {
    jni_boundary!(env, (), {
        let Some(ctx_ptr) = handle_to_context_ptr(handle) else {
            return;
        };
        // SAFETY: `ctx_ptr` is serialized under `FilmicVulkanPreviewSink.lock`.
        let ctx = unsafe { &mut *ctx_ptr };
        ctx.flush_preview_inputs();
    });
}

/// Detaches only the swapchain and `VkSurfaceKHR` before `SurfaceProducer.setSize(width, height)`
/// so `VkInstance`, `VkDevice`, specialized pipelines, and the 3D LUT cache remain warm.
#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_suspendVulkanPreviewSurfaceNative")]
pub extern "system" fn java_suspend_vulkan_preview_surface<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
) {
    jni_boundary!(env, (), {
        let Some(ctx_ptr) = handle_to_context_ptr(handle) else {
            return;
        };
        // SAFETY: `ctx_ptr` is serialized under `FilmicVulkanPreviewSink.lock`.
        let ctx = unsafe { &mut *ctx_ptr };
        if !ctx.suspend_surface() {
            log::warn!(
                "suspendVulkanPreviewSurfaceNative: swapchain suspension skipped after wait_idle failure"
            );
        }
    });
}

/// Rebinds an existing [`VulkanContext`] handle to a resized Android `Surface`, recreating only
/// `VkSurfaceKHR`, `VkSwapchainKHR`, and swapchain-sized intermediate images (`true` on success).
#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_rebindVulkanPreviewSurfaceNative")]
#[must_use]
pub extern "system" fn java_rebind_vulkan_preview_surface<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
    surface: JObject<'local>,
) -> jboolean {
    jni_boundary!(env, JNI_FALSE, {
        if surface.is_null() {
            return JNI_FALSE;
        }
        let Some(ctx_ptr) = handle_to_context_ptr(handle) else {
            return JNI_FALSE;
        };
        // SAFETY: `env` and non-null `surface` are valid JNI handles; `NativeWindowGuard` owns ref.
        let window = unsafe {
            ndk_sys::ANativeWindow_fromSurface(env.get_raw().cast(), surface.as_raw().cast())
        };
        if window.is_null() {
            log::warn!("FilmicVulkanPreview: rebind ANativeWindow_fromSurface returned null");
            return JNI_FALSE;
        }
        // SAFETY: `ctx_ptr` is serialized under `FilmicVulkanPreviewSink.lock`.
        let ctx = unsafe { &mut *ctx_ptr };
        match ctx.rebind_surface(NativeWindowGuard(window)) {
            Ok(()) => JNI_TRUE,
            Err(err) => {
                log::warn!("FilmicVulkanPreview: rebind_surface failed: {err}");
                JNI_FALSE
            }
        }
    })
}

/// Destroys a [`VulkanContext`] handle previously returned by [`java_init_vulkan_preview_surface`].
#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_destroyVulkanPreviewSurfaceNative")]
pub extern "system" fn java_destroy_vulkan_preview_surface<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jlong,
) {
    jni_boundary!(env, (), {
        let Some(ctx_ptr) = handle_to_context_ptr(handle) else {
            return;
        };
        // SAFETY: `ctx_ptr` originates from `context_into_handle` (`Box::into_raw`) and Kotlin's
        // `FilmicVulkanPreviewSink` serializes teardown and clears its handle so each handle is
        // reclaimed at most once.
        drop(unsafe { Box::from_raw(ctx_ptr) });
    });
}
