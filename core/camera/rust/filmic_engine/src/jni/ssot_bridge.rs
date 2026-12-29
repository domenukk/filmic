//! Portable Android + host-JVM (`--features host-jni`) Single Source of Truth JNI entrypoints
//! delegating metering/bounded-AE (`camera-metering`), DNG 1.4/1.7 sensor geometry (`dng-io`),
//! audio DSP / VFR timeline / stream sizing (`yuv-log`), and RFC 8259 recipe JSON merging
//! (`video_pipeline::timeline_json`) directly to Rust with zero Kotlin math duplication.

use camera_metering::{
    AutoExposureLimits, ExposurePair, NormalizedLumaRoi, SensorExposureBounds,
    effective_preview_iso, estimate_scene_metered_exposure_from_luma, evaluate_clamped_ae_release,
    resolve_auto_exposure_limit_exposure_nanos, resolve_bounded_auto_exposure, sample_y_plane_luma,
};
use dng_io::{
    SensorLensCalibrationSource, SensorPixelRect, compose_calibration_and_color_matrix_srational,
    map_hot_pixels_to_raw_buffer, pack_analog_balance_rational, resolve_sensor_black_levels,
    resolve_sensor_lens_geometry, validate_srational_3x3,
};
use jni::objects::{JByteArray, JClass, JFloatArray, JIntArray, JLongArray, JObject, JString};
use yuv_log::{
    ClipTimingInput, EncodeDimensions, compute_pcm16_amplitude_le,
    compute_relative_preview_rotation_degrees, compute_upright_texture_dimensions,
    compute_video_stage_transform, fit_even_encode_dimensions, rebase_display_sample_times_us,
    resolve_clip_timing, select_preview_yuv_size,
};

use super::{
    jni_boundary,
    preview_bridge::{direct_buffer_slice, jstring_to_rust},
};
use crate::video_pipeline::{
    create_audio_stretch_session, destroy_audio_stretch_session, flush_audio_stretch_session_pcm16,
    merge_recipe_json_with_overrides, parse_video_trim_range_us, push_audio_stretch_session_pcm16,
    time_stretch_pcm16_interleaved,
};

const RECT_LEN: usize = 4;
const RESOLVED_GEOMETRY_DOUBLE_COUNT: usize = 24;
const NO_COUNT_SENTINEL: i32 = -1;
const NO_END_US_SENTINEL: i64 = -1;
const PRESENT_FLAG: f64 = 1.0;

fn jbool(v: bool) -> jni::sys::jboolean {
    if v {
        jni::sys::JNI_TRUE
    } else {
        jni::sys::JNI_FALSE
    }
}

fn read_opt_i32_vec(env: &jni::Env<'_>, arr: &JIntArray<'_>) -> Option<Vec<i32>> {
    if arr.is_null() {
        return None;
    }
    let len = match arr.len(env) {
        Ok(len) => len,
        Err(err) => {
            log::warn!("JNI JIntArray::len failed: {err}");
            return None;
        }
    };
    let mut out = vec![0_i32; len];
    if len > 0
        && let Err(err) = arr.get_region(env, 0, &mut out)
    {
        log::warn!("JNI JIntArray::get_region(len={len}) failed: {err}");
        return None;
    }
    Some(out)
}

fn read_opt_f32_vec(env: &jni::Env<'_>, arr: &JFloatArray<'_>) -> Option<Vec<f32>> {
    if arr.is_null() {
        return None;
    }
    let len = match arr.len(env) {
        Ok(len) => len,
        Err(err) => {
            log::warn!("JNI JFloatArray::len failed: {err}");
            return None;
        }
    };
    let mut out = vec![0.0_f32; len];
    if len > 0
        && let Err(err) = arr.get_region(env, 0, &mut out)
    {
        log::warn!("JNI JFloatArray::get_region(len={len}) failed: {err}");
        return None;
    }
    Some(out)
}

fn read_opt_i64_vec(env: &jni::Env<'_>, arr: &JLongArray<'_>) -> Option<Vec<i64>> {
    if arr.is_null() {
        return None;
    }
    let len = match arr.len(env) {
        Ok(len) => len,
        Err(err) => {
            log::warn!("JNI JLongArray::len failed: {err}");
            return None;
        }
    };
    let mut out = vec![0_i64; len];
    if len > 0
        && let Err(err) = arr.get_region(env, 0, &mut out)
    {
        log::warn!("JNI JLongArray::get_region(len={len}) failed: {err}");
        return None;
    }
    Some(out)
}

fn read_opt_rect(env: &jni::Env<'_>, arr: &JIntArray<'_>) -> Option<SensorPixelRect> {
    let vals = read_opt_i32_vec(env, arr)?;
    if vals.len() < RECT_LEN {
        return None;
    }
    Some(SensorPixelRect::new(vals[0], vals[1], vals[2], vals[3]))
}

fn new_i32_array(env: &mut jni::Env<'_>, vals: &[i32]) -> jni::sys::jintArray {
    let Ok(arr) = env.new_int_array(vals.len()) else {
        return std::ptr::null_mut();
    };
    if !vals.is_empty()
        && let Err(err) = arr.set_region(env, 0, vals)
    {
        log::warn!("FilmicSsotJni: JIntArray::set_region failed: {err}");
        return std::ptr::null_mut();
    }
    arr.into_raw()
}

fn new_i64_array(env: &mut jni::Env<'_>, vals: &[i64]) -> jni::sys::jlongArray {
    let Ok(arr) = env.new_long_array(vals.len()) else {
        return std::ptr::null_mut();
    };
    if !vals.is_empty()
        && let Err(err) = arr.set_region(env, 0, vals)
    {
        log::warn!("FilmicSsotJni: JLongArray::set_region failed: {err}");
        return std::ptr::null_mut();
    }
    arr.into_raw()
}

fn new_f32_array(env: &mut jni::Env<'_>, vals: &[f32]) -> jni::sys::jfloatArray {
    let Ok(arr) = env.new_float_array(vals.len()) else {
        return std::ptr::null_mut();
    };
    if !vals.is_empty()
        && let Err(err) = arr.set_region(env, 0, vals)
    {
        log::warn!("FilmicSsotJni: JFloatArray::set_region failed: {err}");
        return std::ptr::null_mut();
    }
    arr.into_raw()
}

fn new_f64_array(env: &mut jni::Env<'_>, vals: &[f64]) -> jni::sys::jdoubleArray {
    let Ok(arr) = env.new_double_array(vals.len()) else {
        return std::ptr::null_mut();
    };
    if !vals.is_empty()
        && let Err(err) = arr.set_region(env, 0, vals)
    {
        log::warn!("FilmicSsotJni: JDoubleArray::set_region failed: {err}");
        return std::ptr::null_mut();
    }
    arr.into_raw()
}

// ---- 1. Metering & Bounded Auto-Exposure (`camera-metering`) ---------------

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_sampleYPlaneLumaDirectNative")]
#[must_use]
pub extern "system" fn java_sample_y_plane_luma_direct<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    buffer: JObject<'local>,
    byte_limit: jni::sys::jint,
    width: jni::sys::jint,
    height: jni::sys::jint,
    row_stride: jni::sys::jint,
    pixel_stride: jni::sys::jint,
    has_spot: jni::sys::jboolean,
    spot_left: jni::sys::jdouble,
    spot_top: jni::sys::jdouble,
    spot_right: jni::sys::jdouble,
    spot_bottom: jni::sys::jdouble,
) -> jni::sys::jdouble {
    jni_boundary!(env, f64::NAN, {
        if width <= 0 || height <= 0 || row_stride < 0 || byte_limit <= 0 {
            return f64::NAN;
        }
        // SAFETY: Caller pins the direct `ByteBuffer` for the synchronous duration of this call.
        let Some(slice) = (unsafe { direct_buffer_slice(env, &buffer) }) else {
            return f64::NAN;
        };
        let usable = &slice[..(byte_limit.cast_unsigned() as usize).min(slice.len())];
        let spot = (has_spot != jni::sys::JNI_FALSE).then_some(NormalizedLumaRoi {
            left: spot_left,
            top: spot_top,
            right: spot_right,
            bottom: spot_bottom,
        });
        sample_y_plane_luma(
            usable,
            width.cast_unsigned() as usize,
            height.cast_unsigned() as usize,
            row_stride.cast_unsigned() as usize,
            pixel_stride.max(1).cast_unsigned() as usize,
            spot,
        )
        .unwrap_or(f64::NAN)
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_sampleYPlaneLumaBytesNative")]
#[must_use]
pub extern "system" fn java_sample_y_plane_luma_bytes<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    bytes: JByteArray<'local>,
    offset: jni::sys::jint,
    limit: jni::sys::jint,
    width: jni::sys::jint,
    height: jni::sys::jint,
    row_stride: jni::sys::jint,
    pixel_stride: jni::sys::jint,
    has_spot: jni::sys::jboolean,
    spot_left: jni::sys::jdouble,
    spot_top: jni::sys::jdouble,
    spot_right: jni::sys::jdouble,
    spot_bottom: jni::sys::jdouble,
) -> jni::sys::jdouble {
    jni_boundary!(env, f64::NAN, {
        if bytes.is_null()
            || width <= 0
            || height <= 0
            || row_stride < 0
            || offset < 0
            || limit <= 0
        {
            return f64::NAN;
        }
        let Ok(raw) = env.convert_byte_array(&bytes) else {
            return f64::NAN;
        };
        let start = (offset.cast_unsigned() as usize).min(raw.len());
        let end = start
            .saturating_add(limit.cast_unsigned() as usize)
            .min(raw.len());
        let spot = (has_spot != jni::sys::JNI_FALSE).then_some(NormalizedLumaRoi {
            left: spot_left,
            top: spot_top,
            right: spot_right,
            bottom: spot_bottom,
        });
        sample_y_plane_luma(
            &raw[start..end],
            width.cast_unsigned() as usize,
            height.cast_unsigned() as usize,
            row_stride.cast_unsigned() as usize,
            pixel_stride.max(1).cast_unsigned() as usize,
            spot,
        )
        .unwrap_or(f64::NAN)
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_estimateSceneMeteredExposureFromLumaNative")]
#[must_use]
pub extern "system" fn java_estimate_scene_metered_exposure_from_luma<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    applied_exp_ns: jni::sys::jlong,
    applied_iso: jni::sys::jint,
    measured_luma_y: jni::sys::jdouble,
    target_luma_y: jni::sys::jdouble,
    sensor_min_exp_ns: jni::sys::jlong,
    sensor_max_exp_ns: jni::sys::jlong,
    sensor_min_iso: jni::sys::jint,
    sensor_max_iso: jni::sys::jint,
) -> jni::sys::jlongArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        let out = estimate_scene_metered_exposure_from_luma(
            ExposurePair::new(
                applied_exp_ns.max(0).cast_unsigned(),
                applied_iso.max(0).cast_unsigned(),
            ),
            measured_luma_y,
            target_luma_y,
            SensorExposureBounds {
                min_exposure_time_ns: sensor_min_exp_ns.max(0).cast_unsigned(),
                max_exposure_time_ns: sensor_max_exp_ns.max(0).cast_unsigned(),
                min_iso: sensor_min_iso.max(0).cast_unsigned(),
                max_iso: sensor_max_iso.max(0).cast_unsigned(),
            },
        );
        new_i64_array(
            env,
            &[out.exposure_time_ns.cast_signed(), i64::from(out.iso)],
        )
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_resolveBoundedAutoExposureNative")]
#[must_use]
pub extern "system" fn java_resolve_bounded_auto_exposure<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    metered_exp_ns: jni::sys::jlong,
    metered_iso: jni::sys::jint,
    sensor_min_exp_ns: jni::sys::jlong,
    sensor_max_exp_ns: jni::sys::jlong,
    sensor_min_iso: jni::sys::jint,
    sensor_max_iso: jni::sys::jint,
    min_exp_ns: jni::sys::jlong,
    max_exp_ns: jni::sys::jlong,
    min_iso: jni::sys::jint,
    max_iso: jni::sys::jint,
    force_resolve: jni::sys::jboolean,
) -> jni::sys::jlongArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        let Some(out) = resolve_bounded_auto_exposure(
            ExposurePair::new(
                metered_exp_ns.max(0).cast_unsigned(),
                metered_iso.max(0).cast_unsigned(),
            ),
            SensorExposureBounds {
                min_exposure_time_ns: sensor_min_exp_ns.max(0).cast_unsigned(),
                max_exposure_time_ns: sensor_max_exp_ns.max(0).cast_unsigned(),
                min_iso: sensor_min_iso.max(0).cast_unsigned(),
                max_iso: sensor_max_iso.max(0).cast_unsigned(),
            },
            AutoExposureLimits {
                min_exposure_time_ns: min_exp_ns.max(0).cast_unsigned(),
                max_exposure_time_ns: max_exp_ns.max(0).cast_unsigned(),
                min_iso: min_iso.max(0).cast_unsigned(),
                max_iso: max_iso.max(0).cast_unsigned(),
            },
            force_resolve != jni::sys::JNI_FALSE,
        ) else {
            return std::ptr::null_mut();
        };
        new_i64_array(
            env,
            &[out.exposure_time_ns.cast_signed(), i64::from(out.iso)],
        )
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_evaluateClampedAeReleaseNative")]
#[must_use]
pub extern "system" fn java_evaluate_clamped_ae_release<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    metered_exp_ns: jni::sys::jlong,
    metered_iso: jni::sys::jint,
    sensor_min_exp_ns: jni::sys::jlong,
    sensor_max_exp_ns: jni::sys::jlong,
    sensor_min_iso: jni::sys::jint,
    sensor_max_iso: jni::sys::jint,
    min_exp_ns: jni::sys::jlong,
    max_exp_ns: jni::sys::jlong,
    min_iso: jni::sys::jint,
    max_iso: jni::sys::jint,
) -> jni::sys::jboolean {
    jni_boundary!(env, jni::sys::JNI_TRUE, {
        jbool(evaluate_clamped_ae_release(
            ExposurePair::new(
                metered_exp_ns.max(0).cast_unsigned(),
                metered_iso.max(0).cast_unsigned(),
            ),
            SensorExposureBounds {
                min_exposure_time_ns: sensor_min_exp_ns.max(0).cast_unsigned(),
                max_exposure_time_ns: sensor_max_exp_ns.max(0).cast_unsigned(),
                min_iso: sensor_min_iso.max(0).cast_unsigned(),
                max_iso: sensor_max_iso.max(0).cast_unsigned(),
            },
            AutoExposureLimits {
                min_exposure_time_ns: min_exp_ns.max(0).cast_unsigned(),
                max_exposure_time_ns: max_exp_ns.max(0).cast_unsigned(),
                min_iso: min_iso.max(0).cast_unsigned(),
                max_iso: max_iso.max(0).cast_unsigned(),
            },
        ))
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_resolveAutoExposureLimitExposureNanosNative")]
#[must_use]
pub extern "system" fn java_resolve_auto_exposure_limit_exposure_nanos<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    min_exp_ns: jni::sys::jlong,
    max_exp_ns: jni::sys::jlong,
    slowest_shutter_s: jni::sys::jdouble,
    fastest_shutter_s: jni::sys::jdouble,
    enforce_reciprocal: jni::sys::jboolean,
    reciprocal_safety_factor: jni::sys::jdouble,
    effective_focal_length_mm: jni::sys::jdouble,
) -> jni::sys::jlongArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        let (min_out, max_out) = resolve_auto_exposure_limit_exposure_nanos(
            min_exp_ns.max(0).cast_unsigned(),
            max_exp_ns.max(0).cast_unsigned(),
            slowest_shutter_s,
            fastest_shutter_s,
            enforce_reciprocal != jni::sys::JNI_FALSE,
            reciprocal_safety_factor,
            effective_focal_length_mm,
        );
        new_i64_array(env, &[min_out.cast_signed(), max_out.cast_signed()])
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_effectivePreviewIsoNative")]
#[must_use]
pub extern "system" fn java_effective_preview_iso<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    base_iso: jni::sys::jint,
    post_raw_sensitivity_boost: jni::sys::jint,
) -> jni::sys::jint {
    jni_boundary!(env, base_iso.max(0), {
        effective_preview_iso(
            base_iso.max(0).cast_unsigned(),
            post_raw_sensitivity_boost.max(0).cast_unsigned(),
        )
        .min(i32::MAX.cast_unsigned())
        .cast_signed()
    })
}

// ---- 2. DNG 1.4/1.7 Sensor Geometry & Calibration (`dng-io`) ---------------

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_resolveSensorLensGeometryNative")]
#[must_use]
pub extern "system" fn java_resolve_sensor_lens_geometry<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    raw_width: jni::sys::jint,
    raw_height: jni::sys::jint,
    is_max_resolution: jni::sys::jboolean,
    p_pre: JIntArray<'local>,
    p_active: JIntArray<'local>,
    p_px_w: jni::sys::jint,
    p_px_h: jni::sys::jint,
    p_intr: JFloatArray<'local>,
    p_dist: JFloatArray<'local>,
    p_legacy: JFloatArray<'local>,
    has_logical: jni::sys::jboolean,
    l_pre: JIntArray<'local>,
    l_active: JIntArray<'local>,
    l_px_w: jni::sys::jint,
    l_px_h: jni::sys::jint,
    l_intr: JFloatArray<'local>,
    l_dist: JFloatArray<'local>,
    l_legacy: JFloatArray<'local>,
) -> jni::sys::jdoubleArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        let p_intr_v = read_opt_f32_vec(env, &p_intr);
        let p_dist_v = read_opt_f32_vec(env, &p_dist);
        let p_legacy_v = read_opt_f32_vec(env, &p_legacy);
        let primary = SensorLensCalibrationSource {
            pre_correction_array: read_opt_rect(env, &p_pre),
            active_array: read_opt_rect(env, &p_active),
            pixel_array_width: (p_px_w > 0).then_some(p_px_w),
            pixel_array_height: (p_px_h > 0).then_some(p_px_h),
            intrinsic_calibration: p_intr_v.as_deref(),
            lens_distortion: p_dist_v.as_deref(),
            legacy_radial_distortion: p_legacy_v.as_deref(),
        };
        let l_intr_v = read_opt_f32_vec(env, &l_intr);
        let l_dist_v = read_opt_f32_vec(env, &l_dist);
        let l_legacy_v = read_opt_f32_vec(env, &l_legacy);
        let logical = (has_logical != jni::sys::JNI_FALSE).then(|| SensorLensCalibrationSource {
            pre_correction_array: read_opt_rect(env, &l_pre),
            active_array: read_opt_rect(env, &l_active),
            pixel_array_width: (l_px_w > 0).then_some(l_px_w),
            pixel_array_height: (l_px_h > 0).then_some(l_px_h),
            intrinsic_calibration: l_intr_v.as_deref(),
            lens_distortion: l_dist_v.as_deref(),
            legacy_radial_distortion: l_legacy_v.as_deref(),
        });
        let res = resolve_sensor_lens_geometry(
            raw_width,
            raw_height,
            is_max_resolution != jni::sys::JNI_FALSE,
            &primary,
            logical.as_ref(),
        );
        let mut packed = [0.0_f64; RESOLVED_GEOMETRY_DOUBLE_COUNT];
        if let Some(intr) = res.lens_intrinsics {
            packed[0] = PRESENT_FLAG;
            for i in 0..5 {
                packed[1 + i] = f64::from(intr[i]);
            }
        }
        if let Some(dist) = res.lens_distortion {
            packed[6] = PRESENT_FLAG;
            for i in 0..5 {
                packed[7 + i] = f64::from(dist[i]);
            }
        }
        if let (Some(px), Some(py), Some(rx), Some(ry)) = (
            res.normalized_pre_correction_center_x,
            res.normalized_pre_correction_center_y,
            res.normalized_raw_center_x,
            res.normalized_raw_center_y,
        ) {
            packed[12] = PRESENT_FLAG;
            packed[13] = px;
            packed[14] = py;
            packed[15] = rx;
            packed[16] = ry;
        }
        if let Some(crop) = res.default_crop {
            packed[17] = PRESENT_FLAG;
            packed[18] = f64::from(crop.origin_x);
            packed[19] = f64::from(crop.origin_y);
            packed[20] = f64::from(crop.width);
            packed[21] = f64::from(crop.height);
        }
        packed[22] = f64::from(res.raw_origin_in_sensor_x);
        packed[23] = f64::from(res.raw_origin_in_sensor_y);
        new_f64_array(env, &packed)
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_resolveSensorBlackLevelsNative")]
#[must_use]
pub extern "system" fn java_resolve_sensor_black_levels<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    p_dyn: JFloatArray<'local>,
    f_dyn: JFloatArray<'local>,
    p_stat: JFloatArray<'local>,
    l_stat: JFloatArray<'local>,
) -> jni::sys::jfloatArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        let (quad, is_rggb) = resolve_sensor_black_levels(
            read_opt_f32_vec(env, &p_dyn).as_deref(),
            read_opt_f32_vec(env, &f_dyn).as_deref(),
            read_opt_f32_vec(env, &p_stat).as_deref(),
            read_opt_f32_vec(env, &l_stat).as_deref(),
        );
        new_f32_array(
            env,
            &[
                quad[0],
                quad[1],
                quad[2],
                quad[3],
                if is_rggb { 1.0 } else { 0.0 },
            ],
        )
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_mapHotPixelsToRawBufferNative")]
#[must_use]
pub extern "system" fn java_map_hot_pixels_to_raw_buffer<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    sensor_xy: JIntArray<'local>,
    raw_width: jni::sys::jint,
    raw_height: jni::sys::jint,
    origin_x: jni::sys::jint,
    origin_y: jni::sys::jint,
) -> jni::sys::jintArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        let Some(pairs) = read_opt_i32_vec(env, &sensor_xy) else {
            return std::ptr::null_mut();
        };
        let mapped =
            map_hot_pixels_to_raw_buffer(&pairs, raw_width, raw_height, origin_x, origin_y);
        if mapped.is_empty() {
            return std::ptr::null_mut();
        }
        new_i32_array(env, &mapped)
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_packAnalogBalanceRationalNative")]
#[must_use]
pub extern "system" fn java_pack_analog_balance_rational<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    gains: JFloatArray<'local>,
) -> jni::sys::jintArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        let Some(v) = read_opt_f32_vec(env, &gains) else {
            return std::ptr::null_mut();
        };
        let Some(packed) = pack_analog_balance_rational(&v) else {
            return std::ptr::null_mut();
        };
        new_i32_array(env, &packed)
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_validateSrational3x3Native")]
#[must_use]
pub extern "system" fn java_validate_srational_3x3<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    packed: JIntArray<'local>,
    require_non_singular: jni::sys::jboolean,
) -> jni::sys::jintArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        let Some(v) = read_opt_i32_vec(env, &packed) else {
            return std::ptr::null_mut();
        };
        let Some(valid) = validate_srational_3x3(&v, require_non_singular != jni::sys::JNI_FALSE)
        else {
            return std::ptr::null_mut();
        };
        new_i32_array(env, &valid)
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_composeCalibrationAndColorMatrixSrationalNative")]
#[must_use]
pub extern "system" fn java_compose_calibration_and_color_matrix_srational<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    calibration: JIntArray<'local>,
    color_matrix: JIntArray<'local>,
) -> jni::sys::jintArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        let cc = read_opt_i32_vec(env, &calibration);
        let cm = read_opt_i32_vec(env, &color_matrix);
        let Some(composed) =
            compose_calibration_and_color_matrix_srational(cc.as_deref(), cm.as_deref())
        else {
            return std::ptr::null_mut();
        };
        new_i32_array(env, &composed)
    })
}

// ---- 3. Audio DSP, Black-Frame Check, VFR Timeline & Geometry (`yuv-log`) --

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_computePcm16AmplitudeNative")]
#[must_use]
pub extern "system" fn java_compute_pcm16_amplitude<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    pcm: JByteArray<'local>,
    length: jni::sys::jint,
) -> jni::sys::jfloatArray {
    const STACK_PCM_BYTES: usize = 4096;
    jni_boundary!(env, std::ptr::null_mut(), {
        let zero_or_null = |env: &mut jni::Env<'_>| {
            if env.exception_check() {
                std::ptr::null_mut()
            } else {
                new_f32_array(env, &[0.0, 0.0])
            }
        };
        if env.exception_check() {
            return std::ptr::null_mut();
        }
        if pcm.is_null() || length <= 0 {
            return zero_or_null(env);
        }
        let Ok(arr_len) = pcm.len(env) else {
            return zero_or_null(env);
        };
        if arr_len == 0 {
            return zero_or_null(env);
        }
        let usable = (length.cast_unsigned() as usize).min(arr_len);
        let amp = if usable <= STACK_PCM_BYTES {
            let mut stack_i8 = [0_i8; STACK_PCM_BYTES];
            if pcm.get_region(env, 0, &mut stack_i8[..usable]).is_err() {
                return zero_or_null(env);
            }
            let bytes: &[u8] = bytemuck::cast_slice(&stack_i8[..usable]);
            compute_pcm16_amplitude_le(bytes)
        } else {
            let Ok(raw) = env.convert_byte_array(&pcm) else {
                return zero_or_null(env);
            };
            compute_pcm16_amplitude_le(&raw[..usable.min(raw.len())])
        };
        if env.exception_check() {
            return std::ptr::null_mut();
        }
        new_f32_array(env, &[amp.rms_linear, amp.peak_linear])
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_isRgb8FrameEffectivelyBlackNative")]
#[must_use]
pub extern "system" fn java_is_rgb8_frame_effectively_black<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    rgb: JByteArray<'local>,
    width: jni::sys::jint,
    height: jni::sys::jint,
) -> jni::sys::jboolean {
    const SAMPLE_GRID_SIZE: usize = 16;
    const RGB_BYTES: usize = 3;
    const BLACK_CHANNEL_THRESHOLD: u8 = 12;
    jni_boundary!(env, jni::sys::JNI_TRUE, {
        if rgb.is_null() || width <= 0 || height <= 0 {
            return jni::sys::JNI_TRUE;
        }
        let Ok(arr_len) = rgb.len(env) else {
            return jni::sys::JNI_TRUE;
        };
        let w = width.cast_unsigned() as usize;
        let h = height.cast_unsigned() as usize;
        let Some(expected) = w.checked_mul(h).and_then(|px| px.checked_mul(RGB_BYTES)) else {
            return jni::sys::JNI_TRUE;
        };
        if arr_len < expected {
            return jni::sys::JNI_TRUE;
        }
        let steps_x = SAMPLE_GRID_SIZE.min(w);
        let steps_y = SAMPLE_GRID_SIZE.min(h);
        let mut px_i8 = [0_i8; RGB_BYTES];
        for gy in 0..steps_y {
            let y = (gy * h) / steps_y;
            for gx in 0..steps_x {
                let x = (gx * w) / steps_x;
                let Ok(base) = jni::sys::jsize::try_from((y * w + x) * RGB_BYTES) else {
                    return jni::sys::JNI_TRUE;
                };
                if rgb.get_region(env, base, &mut px_i8).is_err() {
                    return jni::sys::JNI_TRUE;
                }
                if px_i8[0].cast_unsigned() > BLACK_CHANNEL_THRESHOLD
                    || px_i8[1].cast_unsigned() > BLACK_CHANNEL_THRESHOLD
                    || px_i8[2].cast_unsigned() > BLACK_CHANNEL_THRESHOLD
                {
                    return jni::sys::JNI_FALSE;
                }
            }
        }
        jni::sys::JNI_TRUE
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_rebaseDisplaySampleTimesUsNative")]
#[must_use]
pub extern "system" fn java_rebase_display_sample_times_us<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    sample_times_us: JLongArray<'local>,
) -> jni::sys::jlongArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        let raw = read_opt_i64_vec(env, &sample_times_us).unwrap_or_default();
        let rebased = rebase_display_sample_times_us(&raw);
        new_i64_array(env, &rebased)
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_resolveClipTimingNative")]
#[must_use]
pub extern "system" fn java_resolve_clip_timing<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    sample_times_us: JLongArray<'local>,
    track_frame_rate: jni::sys::jdouble,
    capture_frame_rate: jni::sys::jdouble,
    retriever_frame_count: jni::sys::jint,
    track_duration_us: jni::sys::jlong,
    retriever_duration_ms: jni::sys::jint,
    fallback_fps: jni::sys::jint,
    fallback_duration_ms: jni::sys::jint,
) -> jni::sys::jintArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        let raw = read_opt_i64_vec(env, &sample_times_us).unwrap_or_default();
        let res = resolve_clip_timing(&ClipTimingInput {
            sample_times_us: &raw,
            track_frame_rate: (track_frame_rate.is_finite() && track_frame_rate > 0.0)
                .then_some(track_frame_rate),
            capture_frame_rate: (capture_frame_rate.is_finite() && capture_frame_rate > 0.0)
                .then_some(capture_frame_rate),
            retriever_frame_count: (retriever_frame_count > 0).then_some(retriever_frame_count),
            track_duration_us: (track_duration_us > 0).then_some(track_duration_us),
            retriever_duration_ms: (retriever_duration_ms > 0).then_some(retriever_duration_ms),
            fallback_fps,
            fallback_duration_ms,
        });
        new_i32_array(
            env,
            &[
                res.fps,
                res.duration_ms,
                res.frame_count.unwrap_or(NO_COUNT_SENTINEL),
            ],
        )
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_computeVideoStageTransformNative")]
#[must_use]
pub extern "system" fn java_compute_video_stage_transform<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    sensor_orientation: jni::sys::jint,
    is_front: jni::sys::jboolean,
    device_orientation: jni::sys::jint,
) -> jni::sys::jintArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        let (rot, mirror) = compute_video_stage_transform(
            sensor_orientation,
            is_front != jni::sys::JNI_FALSE,
            device_orientation,
        );
        new_i32_array(env, &[rot, i32::from(mirror)])
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_computeRelativePreviewRotationDegreesNative")]
#[must_use]
pub extern "system" fn java_compute_relative_preview_rotation_degrees<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    sensor_orientation: jni::sys::jint,
    display_rotation: jni::sys::jint,
    is_front: jni::sys::jboolean,
) -> jni::sys::jint {
    jni_boundary!(env, 0, {
        compute_relative_preview_rotation_degrees(
            sensor_orientation,
            display_rotation,
            is_front != jni::sys::JNI_FALSE,
        )
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_fitEvenEncodeDimensionsNative")]
#[must_use]
pub extern "system" fn java_fit_even_encode_dimensions<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    width: jni::sys::jint,
    height: jni::sys::jint,
    max_long_side: jni::sys::jint,
    max_short_side: jni::sys::jint,
    min_dimension: jni::sys::jint,
) -> jni::sys::jintArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        let out =
            fit_even_encode_dimensions(width, height, max_long_side, max_short_side, min_dimension);
        new_i32_array(env, &[out.width, out.height])
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_computeUprightTextureDimensionsNative")]
#[must_use]
pub extern "system" fn java_compute_upright_texture_dimensions<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    negative_width: jni::sys::jint,
    negative_height: jni::sys::jint,
    sensor_orientation: jni::sys::jint,
    preview_width: jni::sys::jint,
    preview_height: jni::sys::jint,
) -> jni::sys::jintArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        let out = compute_upright_texture_dimensions(
            negative_width,
            negative_height,
            sensor_orientation,
            preview_width,
            preview_height,
        );
        new_i32_array(env, &[out.width, out.height])
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_selectPreviewYuvSizeNative")]
#[must_use]
pub extern "system" fn java_select_preview_yuv_size<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    flat_wh: JIntArray<'local>,
    target_width: jni::sys::jint,
    target_height: jni::sys::jint,
    negative_width: jni::sys::jint,
    negative_height: jni::sys::jint,
    aspect_tolerance: jni::sys::jdouble,
) -> jni::sys::jintArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        let Some(raw) = read_opt_i32_vec(env, &flat_wh) else {
            return std::ptr::null_mut();
        };
        let sizes: Vec<EncodeDimensions> = raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| EncodeDimensions {
                width: c[0],
                height: c[1],
            })
            .collect();
        let Some(chosen) = select_preview_yuv_size(
            &sizes,
            target_width,
            target_height,
            negative_width,
            negative_height,
            aspect_tolerance,
        ) else {
            return std::ptr::null_mut();
        };
        new_i32_array(env, &[chosen.width, chosen.height])
    })
}

// ---- 4. Recipe JSON & Video Trim Envelope (`video_pipeline::timeline_json`)

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_mergeRecipeJsonWithOverridesNative")]
#[must_use]
pub extern "system" fn java_merge_recipe_json_with_overrides<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    base_json: JString<'local>,
    override_json: JString<'local>,
    fallback_stock: JString<'local>,
) -> jni::sys::jstring {
    jni_boundary!(env, std::ptr::null_mut(), {
        let base = jstring_to_rust(env, &base_json);
        let ov = (!override_json.is_null()).then(|| jstring_to_rust(env, &override_json));
        let stock = (!fallback_stock.is_null()).then(|| jstring_to_rust(env, &fallback_stock));
        let merged = merge_recipe_json_with_overrides(&base, ov.as_deref(), stock.as_deref());
        match env.new_string(&merged) {
            Ok(js) => js.into_raw(),
            Err(err) => {
                log::warn!("FilmicSsotJni: new_string failed for merged recipe JSON: {err}");
                std::ptr::null_mut()
            }
        }
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_parseVideoTrimRangeUsNative")]
#[must_use]
pub extern "system" fn java_parse_video_trim_range_us<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    recipe_json: JString<'local>,
) -> jni::sys::jlongArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        let raw = jstring_to_rust(env, &recipe_json);
        let parsed = parse_video_trim_range_us(&raw);
        new_i64_array(
            env,
            &[
                parsed.start_us,
                parsed.end_us.unwrap_or(NO_END_US_SENTINEL),
                parsed.playback_speed.to_bits().cast_signed(),
            ],
        )
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_timeStretchPcm16Native")]
#[must_use]
pub extern "system" fn java_time_stretch_pcm16<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    pcm_samples: jni::objects::JShortArray<'local>,
    sample_rate_hz: jni::sys::jint,
    channels: jni::sys::jint,
    speed: jni::sys::jdouble,
) -> jni::sys::jshortArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        if pcm_samples.is_null() {
            return std::ptr::null_mut();
        }
        let Ok(sr) = u32::try_from(sample_rate_hz) else {
            return std::ptr::null_mut();
        };
        let Ok(ch) = usize::try_from(channels) else {
            return std::ptr::null_mut();
        };
        let Ok(sample_count) = pcm_samples.len(env) else {
            return std::ptr::null_mut();
        };
        let mut input = vec![0_i16; sample_count];
        if sample_count > 0
            && let Err(err) = pcm_samples.get_region(env, 0, &mut input)
        {
            log::warn!("FilmicSsotJni: JShortArray::get_region failed: {err}");
            return std::ptr::null_mut();
        }
        let stretched = match time_stretch_pcm16_interleaved(&input, sr, ch, speed) {
            Ok(out) => out,
            Err(err) => {
                log::warn!("FilmicSsotJni: time_stretch_pcm16_interleaved failed: {err}");
                return std::ptr::null_mut();
            }
        };
        let Ok(out_array) = env.new_short_array(stretched.len()) else {
            return std::ptr::null_mut();
        };
        if !stretched.is_empty()
            && let Err(err) = out_array.set_region(env, 0, &stretched)
        {
            log::warn!("FilmicSsotJni: JShortArray::set_region failed: {err}");
            return std::ptr::null_mut();
        }
        out_array.into_raw()
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_createAudioStretchSessionNative")]
#[must_use]
pub extern "system" fn java_create_audio_stretch_session<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    sample_rate_hz: jni::sys::jint,
    channels: jni::sys::jint,
    speed: jni::sys::jdouble,
) -> jni::sys::jlong {
    jni_boundary!(env, 0, {
        let Ok(sr) = u32::try_from(sample_rate_hz) else {
            return 0;
        };
        let Ok(ch) = usize::try_from(channels) else {
            return 0;
        };
        match create_audio_stretch_session(sr, ch, speed) {
            Ok(handle) => {
                if let Ok(id) = i64::try_from(handle) {
                    id
                } else {
                    log::warn!(
                        "FilmicSsotJni: audio stretch session handle {handle} exceeds i64::MAX; destroying"
                    );
                    if !destroy_audio_stretch_session(handle) {
                        log::warn!(
                            "FilmicSsotJni: failed destroying overflowed audio stretch session {handle}"
                        );
                    }
                    0
                }
            }
            Err(err) => {
                log::warn!("FilmicSsotJni: create_audio_stretch_session failed: {err}");
                0
            }
        }
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_pushAudioStretchSessionPcm16Native")]
#[must_use]
pub extern "system" fn java_push_audio_stretch_session_pcm16<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jni::sys::jlong,
    pcm_samples: jni::objects::JShortArray<'local>,
) -> jni::sys::jshortArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        if pcm_samples.is_null() {
            return std::ptr::null_mut();
        }
        let Ok(id) = u64::try_from(handle) else {
            return std::ptr::null_mut();
        };
        let Ok(sample_count) = pcm_samples.len(env) else {
            return std::ptr::null_mut();
        };
        let mut input = vec![0_i16; sample_count];
        if sample_count > 0
            && let Err(err) = pcm_samples.get_region(env, 0, &mut input)
        {
            log::warn!("FilmicSsotJni: JShortArray::get_region failed: {err}");
            return std::ptr::null_mut();
        }
        let stretched = match push_audio_stretch_session_pcm16(id, &input) {
            Ok(out) => out,
            Err(err) => {
                log::warn!("FilmicSsotJni: push_audio_stretch_session_pcm16 failed: {err}");
                return std::ptr::null_mut();
            }
        };
        let Ok(out_array) = env.new_short_array(stretched.len()) else {
            return std::ptr::null_mut();
        };
        if !stretched.is_empty()
            && let Err(err) = out_array.set_region(env, 0, &stretched)
        {
            log::warn!("FilmicSsotJni: JShortArray::set_region failed: {err}");
            return std::ptr::null_mut();
        }
        out_array.into_raw()
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_flushAudioStretchSessionPcm16Native")]
#[must_use]
pub extern "system" fn java_flush_audio_stretch_session_pcm16<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jni::sys::jlong,
) -> jni::sys::jshortArray {
    jni_boundary!(env, std::ptr::null_mut(), {
        let Ok(id) = u64::try_from(handle) else {
            return std::ptr::null_mut();
        };
        let stretched = match flush_audio_stretch_session_pcm16(id) {
            Ok(out) => out,
            Err(err) => {
                log::warn!("FilmicSsotJni: flush_audio_stretch_session_pcm16 failed: {err}");
                return std::ptr::null_mut();
            }
        };
        let Ok(out_array) = env.new_short_array(stretched.len()) else {
            return std::ptr::null_mut();
        };
        if !stretched.is_empty()
            && let Err(err) = out_array.set_region(env, 0, &stretched)
        {
            log::warn!("FilmicSsotJni: JShortArray::set_region failed: {err}");
            return std::ptr::null_mut();
        }
        out_array.into_raw()
    })
}

#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_destroyAudioStretchSessionNative")]
pub extern "system" fn java_destroy_audio_stretch_session<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    handle: jni::sys::jlong,
) {
    jni_boundary!(env, (), {
        if let Ok(id) = u64::try_from(handle)
            && !destroy_audio_stretch_session(id)
        {
            log::debug!("FilmicSsotJni: destroy_audio_stretch_session unknown handle {id}");
        }
    });
}
