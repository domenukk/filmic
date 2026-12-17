//! JNI entrypoints for `NATIVE_VIDEO_SCRATCH` video recording & clip development (`S20.12`, `S22.1`).

use jni::objects::{JClass, JObject};

use super::{
    jni_boundary,
    preview_bridge::{
        bytes_to_jbyte_array_or_null, direct_buffer_raw_mut, direct_buffer_slice,
        jni_yuv_sample_format, jstring_to_rust, with_pooled_rgb_jbyte_array,
        write_u8_slice_to_jbyte_array, yuv_frame_capacity,
    },
};

const fn bool_to_jboolean(ok: bool) -> jni::sys::jboolean {
    if ok {
        jni::sys::JNI_TRUE
    } else {
        jni::sys::JNI_FALSE
    }
}

fn non_empty_trimmed_str(s: &str) -> Option<&str> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_resetVideoRecordingScratchNative")]
pub extern "system" fn java_reset_video_recording_scratch<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
) {
    jni_boundary!(env, (), {
        crate::native_video_bridge::reset_native_video_recording_scratch();
    });
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_encodeScratchToYuvPlanesNative")]
#[must_use]
pub extern "system" fn java_encode_scratch_to_yuv_planes<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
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
        if dst_width <= 0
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
        let v_plane = direct_buffer_raw_mut(env, &v_buf).map(|(v_ptr, v_len)| {
            crate::native_video_bridge::RawYuvPlane {
                ptr: v_ptr,
                len: v_len,
                row_stride: v_row_stride.max(1).cast_unsigned() as usize,
                pixel_stride: v_pixel_stride.max(1).cast_unsigned() as usize,
            }
        });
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
        // SAFETY: `y_buf`, `u_buf`, and `v_buf` are live MediaCodec `Image` plane DirectByteBuffers
        // held exclusively by the video recording thread for the duration of this call.
        let ok = unsafe {
            crate::native_video_bridge::encode_latest_graded_video_to_yuv_planes_raw(
                dst_width.cast_unsigned(),
                dst_height.cast_unsigned(),
                jni_yuv_sample_format(is_10bit_log),
                planes,
            )
        };
        bool_to_jboolean(ok)
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_encodeScratchToYuvByteArrayNative")]
#[must_use]
pub extern "system" fn java_encode_scratch_to_yuv_byte_array<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    dst_width: jni::sys::jint,
    dst_height: jni::sys::jint,
    expected_bytes: jni::sys::jint,
    is_10bit_log: jni::sys::jboolean,
) -> jni::sys::jbyteArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        if dst_width <= 0 || dst_height <= 0 || expected_bytes <= 0 {
            return std::ptr::null_mut();
        }
        let format = jni_yuv_sample_format(is_10bit_log);
        let expected_usize = expected_bytes.cast_unsigned() as usize;
        let mut out = vec![0_u8; yuv_frame_capacity(format, dst_width, dst_height, expected_usize)];
        let written = crate::native_video_bridge::encode_latest_graded_video_to_yuv_buffer(
            dst_width.cast_unsigned(),
            dst_height.cast_unsigned(),
            expected_usize,
            format,
            &mut out,
        );
        bytes_to_jbyte_array_or_null(env, &out[..written])
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_stageYuvForVideoNative")]
#[must_use]
pub extern "system" fn java_stage_yuv_for_video<'local>(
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
    capture_nanos: jni::sys::jlong,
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
        let ok = crate::native_video_bridge::stage_yuv_for_video_at(
            plane(y, y_row_stride, y_pixel_stride),
            plane(u, u_row_stride, u_pixel_stride),
            plane(v, v_row_stride, v_pixel_stride),
            &params,
            capture_nanos,
        );
        bool_to_jboolean(ok)
    })
}

/// Returned by `materializeStagedVideoFrameNative` when no new frame was staged.
const NO_STAGED_VIDEO_FRAME: jni::sys::jlong = jni::sys::jlong::MIN;

/// Converts the newest staged camera frame into the encode source and returns its capture
/// timestamp, or [`NO_STAGED_VIDEO_FRAME`] when nothing new was staged.
#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_materializeStagedVideoFrameNative")]
#[must_use]
pub extern "system" fn java_materialize_staged_video_frame<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
) -> jni::sys::jlong {
    jni_boundary!(env, NO_STAGED_VIDEO_FRAME, {
        crate::native_video_bridge::materialize_staged_video_frame()
            .unwrap_or(NO_STAGED_VIDEO_FRAME)
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_gradeRgbWithRecipeInPlaceNative")]
#[must_use]
pub extern "system" fn java_grade_rgb_with_recipe_in_place<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    rgb_bytes: jni::objects::JByteArray<'local>,
    width: jni::sys::jint,
    height: jni::sys::jint,
    recipe_json: jni::objects::JString<'local>,
    stock_name: jni::objects::JString<'local>,
    frame_index: jni::sys::jlong,
) -> jni::sys::jboolean {
    jni_boundary!(env, jni::sys::JNI_FALSE, {
        if rgb_bytes.is_null() || width <= 0 || height <= 0 {
            return jni::sys::JNI_FALSE;
        }
        let recipe_str = jstring_to_rust(env, &recipe_json);
        let stock_str = jstring_to_rust(env, &stock_name);
        let ok = with_pooled_rgb_jbyte_array(env, &rgb_bytes, |vec| {
            crate::native_video_bridge::grade_rgb_with_recipe_in_place(
                vec,
                width.cast_unsigned(),
                height.cast_unsigned(),
                &recipe_str,
                non_empty_trimmed_str(&stock_str),
                frame_index.max(0).cast_unsigned(),
            ) && write_u8_slice_to_jbyte_array(env, &rgb_bytes, vec)
        })
        .unwrap_or(false);
        bool_to_jboolean(ok)
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_encodeScratchPosterBmpNative")]
#[must_use]
pub extern "system" fn java_encode_scratch_poster_bmp<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
) -> jni::sys::jbyteArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        let Some(bmp) = crate::native_video_bridge::encode_scratch_poster_bmp_bottom_up() else {
            return std::ptr::null_mut();
        };
        bytes_to_jbyte_array_or_null(env, &bmp)
    })
}

/// `[y_row, y_pixel, u_row, u_pixel, v_row, v_pixel]` plane strides.
const PLANE_STRIDE_COUNT: usize = 6;

fn read_positive_stride_arrays(
    env: &jni::Env<'_>,
    src_strides: &jni::objects::JIntArray<'_>,
    dst_strides: &jni::objects::JIntArray<'_>,
) -> Option<([i32; PLANE_STRIDE_COUNT], [i32; PLANE_STRIDE_COUNT])> {
    if src_strides.is_null() || dst_strides.is_null() {
        return None;
    }
    let mut src_s = [0_i32; PLANE_STRIDE_COUNT];
    let mut dst_s = [0_i32; PLANE_STRIDE_COUNT];
    if src_strides.get_region(env, 0, &mut src_s).is_err()
        || dst_strides.get_region(env, 0, &mut dst_s).is_err()
        || src_s.iter().chain(&dst_s).any(|&s| s <= 0)
    {
        return None;
    }
    Some((src_s, dst_s))
}

/// Develops one `MediaCodec`-decoded frame (`YUV_420_888` or `P010` `Image` planes) straight into
/// the encoder's input `Image` planes: `Y'CbCr` → `RGB8` → film-stock grade → encoder `Y'CbCr`
/// (`S7`, `S7b`), with no Java arrays in between.
#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_developDecodedFrameIntoPlanesNative")]
#[must_use]
pub extern "system" fn java_develop_decoded_frame_into_planes<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    src_y: JObject<'local>,
    src_u: JObject<'local>,
    src_v: JObject<'local>,
    src_strides: jni::objects::JIntArray<'local>,
    src_width: jni::sys::jint,
    src_height: jni::sys::jint,
    src_ten_bit: jni::sys::jboolean,
    src_color_standard: jni::sys::jint,
    src_color_transfer: jni::sys::jint,
    src_full_range: jni::sys::jboolean,
    src_rotation_degrees: jni::sys::jint,
    recipe_json: jni::objects::JString<'local>,
    stock_name: jni::objects::JString<'local>,
    frame_index: jni::sys::jlong,
    dst_width: jni::sys::jint,
    dst_height: jni::sys::jint,
    dst_ten_bit: jni::sys::jboolean,
    dst_y: JObject<'local>,
    dst_u: JObject<'local>,
    dst_v: JObject<'local>,
    dst_strides: jni::objects::JIntArray<'local>,
) -> jni::sys::jboolean {
    const FULL_TURN_DEGREES: i32 = 360;
    jni_boundary!(env, jni::sys::JNI_FALSE, {
        if src_width <= 0 || src_height <= 0 || dst_width <= 0 || dst_height <= 0 {
            return jni::sys::JNI_FALSE;
        }
        let Some((src_s, dst_s)) = read_positive_stride_arrays(env, &src_strides, &dst_strides)
        else {
            return jni::sys::JNI_FALSE;
        };
        let stride = |s: i32| s.cast_unsigned() as usize;
        let recipe_str = jstring_to_rust(env, &recipe_json);
        let stock_str = jstring_to_rust(env, &stock_name);
        // SAFETY: the source planes belong to a decoder output `Image` that the Kotlin caller keeps
        // open (and does not release to the codec) for the duration of this synchronous call.
        let planes = unsafe {
            (
                direct_buffer_slice(env, &src_y),
                direct_buffer_slice(env, &src_u),
                direct_buffer_slice(env, &src_v),
            )
        };
        let (Some(y), Some(u), Some(v)) = planes else {
            return jni::sys::JNI_FALSE;
        };
        let raw_plane = |obj: &JObject<'local>, row: i32, pix: i32| {
            direct_buffer_raw_mut(env, obj).map(|(ptr, len)| {
                crate::native_video_bridge::RawYuvPlane {
                    ptr,
                    len,
                    row_stride: stride(row),
                    pixel_stride: stride(pix),
                }
            })
        };
        let (Some(luma_plane), Some(blue_plane)) = (
            raw_plane(&dst_y, dst_s[0], dst_s[1]),
            raw_plane(&dst_u, dst_s[2], dst_s[3]),
        ) else {
            return jni::sys::JNI_FALSE;
        };
        let red_plane = raw_plane(&dst_v, dst_s[4], dst_s[5]);
        let rotation_degrees =
            u16::try_from(src_rotation_degrees.rem_euclid(FULL_TURN_DEGREES)).unwrap_or(0);
        let format = crate::native_video_bridge::DecodedFrameFormat {
            width: src_width.cast_unsigned(),
            height: src_height.cast_unsigned(),
            bits: if src_ten_bit == jni::sys::JNI_FALSE {
                crate::native_video_bridge::DecodedSampleBits::Eight
            } else {
                crate::native_video_bridge::DecodedSampleBits::TenInSixteen
            },
            matrix: crate::native_video_bridge::DecodedYuvMatrix::from_android_color_standard(
                src_color_standard,
            ),
            full_range: src_full_range != jni::sys::JNI_FALSE,
            transfer: crate::native_video_bridge::DecodedTransfer::from_android_color_transfer(
                src_color_transfer,
            ),
            rotation_degrees,
        };
        let src_plane = |data, row: i32, pix: i32| crate::yuv_preview::YuvPlane {
            data,
            row_stride: stride(row),
            pixel_stride: stride(pix),
        };
        let planes = crate::native_video_bridge::RawYuvPlanes {
            y: luma_plane,
            u: blue_plane,
            v: red_plane,
        };
        // SAFETY: the destination planes are live encoder input `Image` DirectByteBuffers held
        // exclusively by the develop thread for the duration of this call.
        let ok = unsafe {
            crate::native_video_bridge::develop_decoded_frame_into_planes(
                [
                    src_plane(y, src_s[0], src_s[1]),
                    src_plane(u, src_s[2], src_s[3]),
                    src_plane(v, src_s[4], src_s[5]),
                ],
                &format,
                &recipe_str,
                non_empty_trimmed_str(&stock_str),
                frame_index.max(0).cast_unsigned(),
                (
                    dst_width.cast_unsigned(),
                    dst_height.cast_unsigned(),
                    jni_yuv_sample_format(dst_ten_bit),
                ),
                planes,
            )
        };
        bool_to_jboolean(ok)
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_setVideoRecordingActiveNative")]
pub extern "system" fn java_set_video_recording_active<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    active: jni::sys::jboolean,
) {
    jni_boundary!(env, (), {
        crate::workload_priority::set_video_recording_active(active != jni::sys::JNI_FALSE);
    });
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_setStillCaptureActiveNative")]
pub extern "system" fn java_set_still_capture_active<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    active: jni::sys::jboolean,
) {
    jni_boundary!(env, (), {
        crate::workload_priority::set_still_capture_active(active != jni::sys::JNI_FALSE);
    });
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_shouldPauseVideoDevelopmentNative")]
#[must_use]
pub extern "system" fn java_should_pause_video_development<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
) -> jni::sys::jboolean {
    jni_boundary!(env, jni::sys::JNI_FALSE, {
        bool_to_jboolean(crate::workload_priority::should_pause_video_development())
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_waitForVideoDevelopmentSlotNative")]
#[must_use]
pub extern "system" fn java_wait_for_video_development_slot<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    timeout_ms: jni::sys::jint,
) -> jni::sys::jboolean {
    jni_boundary!(env, jni::sys::JNI_TRUE, {
        let clamped_ms = timeout_ms.max(0).cast_unsigned();
        bool_to_jboolean(crate::workload_priority::wait_until_video_development_allowed(clamped_ms))
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_setVideoDevelopScratchRetentionActiveNative")]
pub extern "system" fn java_set_video_develop_scratch_retention_active<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    active: jni::sys::jboolean,
) {
    jni_boundary!(env, (), {
        crate::gpu_compute_pipeline::set_external_scratch_retention_active(
            active != jni::sys::JNI_FALSE,
        );
    });
}
