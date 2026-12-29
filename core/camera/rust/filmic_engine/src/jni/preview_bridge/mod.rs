//! JNI entrypoints for `co.dmnk.filmic.FilmicNativePreviewBridge` (`S20.9`, `S20.12`, `S63.2`).

#[cfg(target_os = "android")]
mod bitmap_poster;
mod helpers;
mod metadata;
#[cfg(target_os = "android")]
mod vulkan_surface;

#[cfg(target_os = "android")]
pub use bitmap_poster::java_extract_bitmap_poster_bmp;
use helpers::mutate_rgb_jbyte_array_in_place;
pub(super) use helpers::{
    bytes_to_jbyte_array_or_null, direct_buffer_raw_mut, direct_buffer_slice,
    jni_yuv_sample_format, jstring_to_rust, with_pooled_rgb_jbyte_array,
    write_u8_slice_to_jbyte_array, yuv_frame_capacity,
};
use jni::objects::{JClass, JObject};
pub use metadata::*;
#[cfg(target_os = "android")]
pub use vulkan_surface::{
    java_destroy_vulkan_preview_surface, java_flush_vulkan_preview_inputs,
    java_init_vulkan_preview_surface, java_render_vulkan_preview_hardware_buffer_slot,
};

use super::jni_boundary;

/// Converts a Camera2 `YUV_420_888` preview frame (three direct plane buffers) to RGB8 natively
/// and publishes it into the shared preview pool, replacing the slow Kotlin per-pixel loop.
#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_convertYuvAndPublish")]
#[must_use]
pub extern "system" fn java_convert_yuv_and_publish<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    y_buf: JObject<'local>,
    u_buf: JObject<'local>,
    v_buf: JObject<'local>,
    y_row_stride: jni::sys::jint,
    y_pixel_stride: jni::sys::jint,
    u_row_stride: jni::sys::jint,
    u_pixel_stride: jni::sys::jint,
    v_row_stride: jni::sys::jint,
    v_pixel_stride: jni::sys::jint,
    src_width: jni::sys::jint,
    src_height: jni::sys::jint,
    target_width: jni::sys::jint,
    target_height: jni::sys::jint,
    sensor_orientation_degrees: jni::sys::jint,
    mirror_horizontal: jni::sys::jboolean,
    crop_factor: jni::sys::jdouble,
) -> jni::sys::jboolean {
    jni_boundary!(env, jni::sys::JNI_FALSE, {
        let strides = [
            y_row_stride,
            y_pixel_stride,
            u_row_stride,
            u_pixel_stride,
            v_row_stride,
            v_pixel_stride,
        ];
        if strides.iter().any(|&s| s <= 0)
            || src_width <= 0
            || src_height <= 0
            || target_width <= 0
            || target_height <= 0
        {
            return jni::sys::JNI_FALSE;
        }
        // SAFETY: the plane buffers belong to an `Image` held open by the Kotlin caller for the
        // duration of this synchronous call.
        let planes = unsafe {
            (
                direct_buffer_slice(env, &y_buf),
                direct_buffer_slice(env, &u_buf),
                direct_buffer_slice(env, &v_buf),
            )
        };
        let (Some(y), Some(u), Some(v)) = planes else {
            return jni::sys::JNI_FALSE;
        };
        let params = crate::yuv_preview::YuvToRgbParams {
            src_width: src_width.cast_unsigned(),
            src_height: src_height.cast_unsigned(),
            target_width: target_width.cast_unsigned(),
            target_height: target_height.cast_unsigned(),
            sensor_orientation_degrees,
            mirror_horizontal: mirror_horizontal != jni::sys::JNI_FALSE,
            crop_factor,
        };
        let plane = |data, row: jni::sys::jint, pix: jni::sys::jint| crate::yuv_preview::YuvPlane {
            data,
            row_stride: row.cast_unsigned() as usize,
            pixel_stride: pix.cast_unsigned() as usize,
        };
        let start = crate::constants::Stopwatch::start();
        let mut converted = false;
        let published = crate::preview_buffer::update_native_preview_with(
            params.target_width,
            params.target_height,
            |dst| {
                converted = crate::yuv_preview::yuv420_to_rgb_into(
                    plane(y, y_row_stride, y_pixel_stride),
                    plane(u, u_row_stride, u_pixel_stride),
                    plane(v, v_row_stride, v_pixel_stride),
                    &params,
                    dst,
                );
            },
        );
        crate::perf_trace::record("yuv_convert", start.elapsed_ms_f64());
        if published && converted {
            jni::sys::JNI_TRUE
        } else {
            jni::sys::JNI_FALSE
        }
    })
}

/// Copies the latest Rust-converted preview frame (RGB8, `width * height * 3`) into the
/// caller-provided `dst` array, e.g. for the Android video recorder. Returns `false` if no
/// frame of that size is available or `dst` is too small.
#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_copyLatestPreviewRgbNative")]
#[must_use]
pub extern "system" fn java_copy_latest_preview_rgb<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    dst: jni::objects::JByteArray<'local>,
    width: jni::sys::jint,
    height: jni::sys::jint,
) -> jni::sys::jboolean {
    jni_boundary!(env, jni::sys::JNI_FALSE, {
        if dst.is_null() || width <= 0 || height <= 0 {
            return jni::sys::JNI_FALSE;
        }
        let Some(frame) = crate::preview_buffer::latest_native_preview_rgb(
            width.cast_unsigned(),
            height.cast_unsigned(),
        ) else {
            return jni::sys::JNI_FALSE;
        };
        let Ok(dst_len) = dst.len(env) else {
            return jni::sys::JNI_FALSE;
        };
        if dst_len < frame.len() {
            return jni::sys::JNI_FALSE;
        }
        if !write_u8_slice_to_jbyte_array(env, &dst, &frame) {
            return jni::sys::JNI_FALSE;
        }
        jni::sys::JNI_TRUE
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_buildStructuredTestPatternRgbNative")]
#[must_use]
pub extern "system" fn java_build_structured_test_pattern_rgb<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    width: jni::sys::jint,
    height: jni::sys::jint,
) -> jni::sys::jbyteArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        let w = width.max(1).cast_unsigned();
        let h = height.max(1).cast_unsigned();
        let bytes = crate::native_video_bridge::build_structured_test_pattern_rgb(w, h);
        bytes_to_jbyte_array_or_null(env, &bytes)
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_gradeRgbFrameInPlaceNative")]
#[must_use]
pub extern "system" fn java_grade_rgb_frame_in_place<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    rgb_bytes: jni::objects::JByteArray<'local>,
    width: jni::sys::jint,
    height: jni::sys::jint,
    is_hlg: jni::sys::jboolean,
    exposure_ev: jni::sys::jfloat,
    contrast: jni::sys::jfloat,
    warmth: jni::sys::jfloat,
    tint: jni::sys::jfloat,
    saturation: jni::sys::jfloat,
    highlight_rolloff: jni::sys::jfloat,
    shadow_lift: jni::sys::jfloat,
    grain_amount: jni::sys::jfloat,
    frame_seed: jni::sys::jint,
    is_already_log_encoded: jni::sys::jboolean,
) -> jni::sys::jboolean {
    jni_boundary!(env, jni::sys::JNI_FALSE, {
        let params = crate::native_video_bridge::NativeVideoGradeParams {
            exposure_ev,
            contrast,
            warmth,
            tint,
            saturation,
            highlight_rolloff,
            shadow_lift,
            grain_amount,
        };
        mutate_rgb_jbyte_array_in_place(env, &rgb_bytes, width, height, |vec, w, h| {
            crate::native_video_bridge::grade_rgb_frame_in_place(
                vec,
                w,
                h,
                is_hlg != jni::sys::JNI_FALSE,
                &params,
                frame_seed,
                is_already_log_encoded != jni::sys::JNI_FALSE,
            )
        })
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_unpackArgbToRgbNative")]
#[must_use]
pub extern "system" fn java_unpack_argb_to_rgb<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    argb_pixels: jni::objects::JIntArray<'local>,
) -> jni::sys::jbyteArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        if argb_pixels.is_null() {
            return std::ptr::null_mut();
        }
        let Ok(len_usize) = argb_pixels.len(env) else {
            return std::ptr::null_mut();
        };
        if len_usize == 0 {
            return std::ptr::null_mut();
        }
        let Some(rgb_len) = len_usize.checked_mul(crate::constants::RGB_CHANNELS) else {
            return std::ptr::null_mut();
        };
        let mut ints = vec![0_i32; len_usize];
        if argb_pixels.get_region(env, 0, &mut ints).is_err() {
            return std::ptr::null_mut();
        }
        let mut rgb = vec![0_u8; rgb_len];
        if !crate::native_video_bridge::unpack_argb_ints_to_rgb(&ints, &mut rgb) {
            return std::ptr::null_mut();
        }
        bytes_to_jbyte_array_or_null(env, &rgb)
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_encodeRgbToBmpBottomUpNative")]
#[must_use]
pub extern "system" fn java_encode_rgb_to_bmp_bottom_up<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    rgb_bytes: jni::objects::JByteArray<'local>,
    width: jni::sys::jint,
    height: jni::sys::jint,
) -> jni::sys::jbyteArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        if env.exception_check() {
            return std::ptr::null_mut();
        }
        let rgb = if rgb_bytes.is_null() {
            Vec::new()
        } else {
            match env.convert_byte_array(&rgb_bytes) {
                Ok(bytes) => bytes,
                Err(err) => {
                    log::warn!(
                        "FilmicNativePreview: failed to convert rgb_bytes JByteArray: {err}"
                    );
                    if env.exception_check() {
                        return std::ptr::null_mut();
                    }
                    Vec::new()
                }
            }
        };
        let w = width.max(0).cast_unsigned();
        let h = height.max(0).cast_unsigned();
        let bmp = crate::native_video_bridge::encode_rgb_to_bmp_bottom_up(&rgb, w, h);
        if env.exception_check() {
            return std::ptr::null_mut();
        }
        bytes_to_jbyte_array_or_null(env, &bmp)
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_encodeRgbToYuvPlanesNative")]
#[must_use]
pub extern "system" fn java_encode_rgb_to_yuv_planes<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    rgb_bytes: jni::objects::JByteArray<'local>,
    src_width: jni::sys::jint,
    src_height: jni::sys::jint,
    dst_width: jni::sys::jint,
    dst_height: jni::sys::jint,
    is_10bit_log: jni::sys::jboolean,
    y_buf: JObject<'local>,
    y_row_stride: jni::sys::jint,
    y_pixel_stride: jni::sys::jint,
    u_buf: JObject<'local>,
    u_row_stride: jni::sys::jint,
    u_pixel_stride: jni::sys::jint,
    v_buf: JObject<'local>,
    v_row_stride: jni::sys::jint,
    v_pixel_stride: jni::sys::jint,
) -> jni::sys::jboolean {
    jni_boundary!(env, jni::sys::JNI_FALSE, {
        if rgb_bytes.is_null()
            || src_width <= 0
            || src_height <= 0
            || dst_width <= 0
            || dst_height <= 0
            || y_row_stride <= 0
            || y_pixel_stride <= 0
            || u_row_stride <= 0
            || u_pixel_stride <= 0
        {
            return jni::sys::JNI_FALSE;
        }
        let Some((y_ptr, y_len)) = direct_buffer_raw_mut(env, &y_buf) else {
            return jni::sys::JNI_FALSE;
        };
        let Some((u_ptr, u_len)) = direct_buffer_raw_mut(env, &u_buf) else {
            return jni::sys::JNI_FALSE;
        };
        let v_plane = if v_buf.is_null() {
            None
        } else {
            if v_row_stride <= 0 || v_pixel_stride <= 0 {
                return jni::sys::JNI_FALSE;
            }
            direct_buffer_raw_mut(env, &v_buf).map(|(v_ptr, v_len)| {
                crate::native_video_bridge::RawYuvPlane {
                    ptr: v_ptr,
                    len: v_len,
                    row_stride: v_row_stride.cast_unsigned() as usize,
                    pixel_stride: v_pixel_stride.cast_unsigned() as usize,
                }
            })
        };
        let y_plane = crate::native_video_bridge::RawYuvPlane {
            ptr: y_ptr,
            len: y_len,
            row_stride: y_row_stride.cast_unsigned() as usize,
            pixel_stride: y_pixel_stride.cast_unsigned() as usize,
        };
        let u_plane = crate::native_video_bridge::RawYuvPlane {
            ptr: u_ptr,
            len: u_len,
            row_stride: u_row_stride.cast_unsigned() as usize,
            pixel_stride: u_pixel_stride.cast_unsigned() as usize,
        };
        let planes = crate::native_video_bridge::RawYuvPlanes {
            y: y_plane,
            u: u_plane,
            v: v_plane,
        };
        let format = jni_yuv_sample_format(is_10bit_log);
        let ok = with_pooled_rgb_jbyte_array(env, &rgb_bytes, |rgb| {
            let request = crate::native_video_bridge::YuvEncodeRequest {
                rgb,
                src_width: src_width.cast_unsigned(),
                src_height: src_height.cast_unsigned(),
                dst_width: dst_width.cast_unsigned(),
                dst_height: dst_height.cast_unsigned(),
                format,
            };
            // SAFETY: `y_buf`, `u_buf`, and `v_buf` are live MediaCodec `Image` plane DirectByteBuffers
            // held exclusively by the video recording thread for the duration of this call.
            unsafe { crate::native_video_bridge::encode_rgb_to_yuv_planes_raw(&request, planes) }
        })
        .unwrap_or(false);
        if ok {
            jni::sys::JNI_TRUE
        } else {
            jni::sys::JNI_FALSE
        }
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_encodeRgbToYuvByteArrayNative")]
#[must_use]
pub extern "system" fn java_encode_rgb_to_yuv_byte_array<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    rgb_bytes: jni::objects::JByteArray<'local>,
    src_width: jni::sys::jint,
    src_height: jni::sys::jint,
    dst_width: jni::sys::jint,
    dst_height: jni::sys::jint,
    expected_bytes: jni::sys::jint,
    is_10bit_log: jni::sys::jboolean,
) -> jni::sys::jbyteArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        if rgb_bytes.is_null()
            || src_width <= 0
            || src_height <= 0
            || dst_width <= 0
            || dst_height <= 0
            || expected_bytes <= 0
        {
            return std::ptr::null_mut();
        }
        let Ok(rgb) = env.convert_byte_array(&rgb_bytes) else {
            return std::ptr::null_mut();
        };
        let format = jni_yuv_sample_format(is_10bit_log);
        let expected_usize = expected_bytes.cast_unsigned() as usize;
        let mut out = vec![0_u8; yuv_frame_capacity(format, dst_width, dst_height, expected_usize)];
        let request = crate::native_video_bridge::YuvEncodeRequest {
            rgb: &rgb,
            src_width: src_width.cast_unsigned(),
            src_height: src_height.cast_unsigned(),
            dst_width: dst_width.cast_unsigned(),
            dst_height: dst_height.cast_unsigned(),
            format,
        };
        let written = crate::native_video_bridge::encode_rgb_to_yuv_buffer(
            &request,
            expected_usize,
            &mut out,
        );
        bytes_to_jbyte_array_or_null(env, &out[..written])
    })
}
