//! Recipe parsing, XMP sidecar, MP4 box, video-mode benchmark, lens geometry, and logging JNI
//! entrypoints for `co.dmnk.filmic.FilmicNativePreviewBridge`.

use jni::objects::JClass;

use super::helpers::{
    bytes_to_jbyte_array_or_null, i32_slice_to_jint_array_or_null, jstring_to_rust,
};
use crate::jni::jni_boundary;

const NATIVE_GRADE_PARAM_COUNT: usize = 8;
const MAX_JNI_BENCHMARK_MODES: usize = 32;
const FORMAT_TUPLE_WORDS: usize = 3;

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_parseRecipeGradeParamsNative")]
#[must_use]
pub extern "system" fn java_parse_recipe_grade_params<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    recipe_json: jni::objects::JString<'local>,
) -> jni::sys::jfloatArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        let json_str = jstring_to_rust(env, &recipe_json);
        if crate::native_video_bridge::sync_active_video_recipe_from_json(&json_str) {
            log::debug!("Registered active FilmRecipe for native video recording");
        }
        let floats =
            crate::native_video_bridge::NativeVideoGradeParams::from_recipe_json(&json_str)
                .to_floats();
        let Ok(arr) = env.new_float_array(NATIVE_GRADE_PARAM_COUNT) else {
            return std::ptr::null_mut();
        };
        if let Err(err) = arr.set_region(env, 0, &floats) {
            log::warn!("FilmicNativePreview: JFloatArray::set_region failed: {err}");
            return std::ptr::null_mut();
        }
        arr.into_raw()
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_buildXmpSidecarXmlNative")]
#[must_use]
pub extern "system" fn java_build_xmp_sidecar_xml<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    recipe_json: jni::objects::JString<'local>,
    log_source: jni::objects::JString<'local>,
    width: jni::sys::jint,
    height: jni::sys::jint,
    fps: jni::sys::jint,
) -> jni::sys::jstring {
    jni_boundary!(env, std::ptr::null_mut(), {
        let recipe = jstring_to_rust(env, &recipe_json);
        let source = jstring_to_rust(env, &log_source);
        let xml = crate::native_video_bridge::build_video_xmp_sidecar_xml(
            &recipe,
            &source,
            width.max(0).cast_unsigned(),
            height.max(0).cast_unsigned(),
            fps.max(0).cast_unsigned(),
        );
        match env.new_string(&xml) {
            Ok(js) => js.into_raw(),
            Err(err) => {
                log::warn!("FilmicNativePreview: new_string failed for XMP sidecar: {err}");
                std::ptr::null_mut()
            }
        }
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_xmpSidecarMatchesRecipeNative")]
#[must_use]
pub extern "system" fn java_xmp_sidecar_matches_recipe<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    xmp_xml: jni::objects::JString<'local>,
    target_recipe_json: jni::objects::JString<'local>,
) -> jni::sys::jboolean {
    jni_boundary!(env, jni::sys::JNI_FALSE, {
        let xml = jstring_to_rust(env, &xmp_xml);
        let target = jstring_to_rust(env, &target_recipe_json);
        if crate::native_video_bridge::video_xmp_sidecar_matches_recipe(&xml, &target) {
            jni::sys::JNI_TRUE
        } else {
            jni::sys::JNI_FALSE
        }
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_buildMp4ColrBox10BitNative")]
#[must_use]
pub extern "system" fn java_build_mp4_colr_box_10bit<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    log_source: jni::objects::JString<'local>,
) -> jni::sys::jbyteArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        let source = jstring_to_rust(env, &log_source);
        let colr = crate::native_video_bridge::build_mp4_colr_box_for_log_wire(&source);
        bytes_to_jbyte_array_or_null(env, &colr)
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_parseSyntheticMp4HeaderNative")]
#[must_use]
pub extern "system" fn java_parse_synthetic_mp4_header<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    header_bytes: jni::objects::JByteArray<'local>,
) -> jni::sys::jintArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        if header_bytes.is_null() {
            return std::ptr::null_mut();
        }
        let Ok(bytes) = env.convert_byte_array(&header_bytes) else {
            return std::ptr::null_mut();
        };
        let Some(parsed) = crate::native_video_bridge::parse_synthetic_mp4_header_bytes(&bytes)
        else {
            return std::ptr::null_mut();
        };
        i32_slice_to_jint_array_or_null(env, &parsed)
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_planAndBenchmarkVideoModesNative")]
#[must_use]
pub extern "system" fn java_plan_and_benchmark_video_modes<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    hardware_formats: jni::objects::JIntArray<'local>,
    can_export_4k: jni::sys::jboolean,
    can_export_1080p: jni::sys::jboolean,
    can_export_720p: jni::sys::jboolean,
) -> jni::sys::jdoubleArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        let formats: Vec<(u32, u32, u32)> = if hardware_formats.is_null() {
            Vec::new()
        } else {
            let len = hardware_formats.len(env).unwrap_or(0);
            let mut raw = vec![0_i32; len];
            if len > 0 && hardware_formats.get_region(env, 0, &mut raw).is_ok() {
                raw.as_chunks::<FORMAT_TUPLE_WORDS>()
                    .0
                    .iter()
                    .map(|c| {
                        (
                            c[0].max(0).cast_unsigned(),
                            c[1].max(0).cast_unsigned(),
                            c[2].max(0).cast_unsigned(),
                        )
                    })
                    .collect()
            } else {
                Vec::new()
            }
        };
        let mut out_entries = vec![
            0.0_f64;
            MAX_JNI_BENCHMARK_MODES
                * crate::native_video_bridge::BENCHMARK_MODE_FIELD_COUNT
        ];
        let count = crate::native_video_bridge::plan_and_benchmark_video_modes(
            &formats,
            can_export_4k != jni::sys::JNI_FALSE,
            can_export_1080p != jni::sys::JNI_FALSE,
            can_export_720p != jni::sys::JNI_FALSE,
            &mut out_entries,
        );
        let Some(written_floats) =
            count.checked_mul(crate::native_video_bridge::BENCHMARK_MODE_FIELD_COUNT)
        else {
            return std::ptr::null_mut();
        };
        let Ok(arr) = env.new_double_array(written_floats) else {
            return std::ptr::null_mut();
        };
        if written_floats > 0
            && let Err(err) = arr.set_region(env, 0, &out_entries[..written_floats])
        {
            log::warn!("FilmicNativePreview: JDoubleArray::set_region failed: {err}");
            return std::ptr::null_mut();
        }
        arr.into_raw()
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_fitDimensionsWithinNative")]
#[must_use]
pub extern "system" fn java_fit_dimensions_within<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    src_width: jni::sys::jint,
    src_height: jni::sys::jint,
    max_width: jni::sys::jint,
    max_height: jni::sys::jint,
    sensor_orientation_degrees: jni::sys::jint,
) -> jni::sys::jintArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        let (w, h) = crate::yuv_preview::fit_dimensions_within(
            src_width.max(1).cast_unsigned(),
            src_height.max(1).cast_unsigned(),
            max_width.max(1).cast_unsigned(),
            max_height.max(1).cast_unsigned(),
            sensor_orientation_degrees,
        );
        let pair = [w.cast_signed(), h.cast_signed()];
        i32_slice_to_jint_array_or_null(env, &pair)
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_equivalentFocalFromSensorMmNative")]
#[must_use]
pub extern "system" fn java_equivalent_focal_from_sensor_mm<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    focal_length_mm: jni::sys::jdouble,
    sensor_width_mm: jni::sys::jdouble,
    sensor_height_mm: jni::sys::jdouble,
) -> jni::sys::jdouble {
    jni_boundary!(env, crate::capture::lens::DEFAULT_EQUIVALENT_FOCAL_MM, {
        crate::capture::lens::equivalent_focal_from_sensor_mm(
            focal_length_mm,
            sensor_width_mm,
            sensor_height_mm,
        )
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_parseRecipeGradeParamsPureNative")]
#[must_use]
pub extern "system" fn java_parse_recipe_grade_params_pure<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    recipe_json: jni::objects::JString<'local>,
) -> jni::sys::jfloatArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        let json_str = jstring_to_rust(env, &recipe_json);
        let floats =
            crate::native_video_bridge::NativeVideoGradeParams::from_recipe_json(&json_str)
                .to_floats();
        let Ok(arr) = env.new_float_array(NATIVE_GRADE_PARAM_COUNT) else {
            return std::ptr::null_mut();
        };
        if let Err(err) = arr.set_region(env, 0, &floats) {
            log::warn!("FilmicNativePreview: JFloatArray::set_region failed: {err}");
            return std::ptr::null_mut();
        }
        arr.into_raw()
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_setNativeStageLoggingEnabledNative")]
pub extern "system" fn java_set_native_stage_logging_enabled<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    enabled: jni::sys::jboolean,
) {
    jni_boundary!(env, (), {
        #[cfg(target_os = "android")]
        crate::jni::android_logger::set_native_stage_logging_enabled(
            enabled != jni::sys::JNI_FALSE,
        );
        #[cfg(not(target_os = "android"))]
        log::debug!(
            "FilmicNativePreview: host JVM stage logging toggle ignored (enabled={})",
            enabled != jni::sys::JNI_FALSE,
        );
    });
}
