//! Android Camera2 `RAW_SENSOR` / `RAW10` / `RAW12` direct-buffer DNG writer JNI bridge.

use std::{fs::File, io::BufWriter};

use jni::objects::{JByteBuffer, JClass, JDoubleArray, JFloatArray, JIntArray, JString};

use crate::{
    capture::{
        exif_xmp::CaptureTimestamp,
        transform::{PixelSize, TiffOrientation},
    },
    constants::{MAX_UTC_OFFSET_MINUTES, MIN_UTC_OFFSET_MINUTES},
    jni::{ILLEGAL_ARGUMENT_EXCEPTION, RUNTIME_EXCEPTION, jni_boundary, throw_jni_exception},
    pipeline::{
        cfa::BayerCfa,
        dng::{
            CaptureAcquisition, DngCompressionMode, LensShadingGrid, SensorBlackLevels,
            SensorDngMetadata, SensorDngOpticalCalibration, SensorRawFormat, Srational, Urational,
            sensor_dng::{
                PostRawExposureMetadata, SensorColorCalibration, SensorPlaneInput,
                write_sensor_raw_dng_with_color_calibration,
            },
        },
        dng_opcode::{build_camera2_warp_rectilinear_opcode_list3, build_hot_pixel_opcode_list1},
    },
};

const SRATIONAL_3X3_COMPONENTS: usize = 9;
const SRATIONAL_3X3_INT_LEN: usize = SRATIONAL_3X3_COMPONENTS * 2;
const URATIONAL_VEC3_COMPONENTS: usize = 3;
const URATIONAL_VEC3_INT_LEN: usize = URATIONAL_VEC3_COMPONENTS * 2;
const CFA_QUAD_CHANNELS: usize = 4;
const DEFAULT_ANDROID_BLACK_LEVEL: f32 = 64.0;
const DNG_WRITER_BUFFER_BYTES: usize = 256 * 1024;
const MAX_NOISE_PROFILE_ELEMENTS: usize = 16;
const MAX_LENS_DISTORTION_ELEMENTS: usize = 8;
const MAX_LENS_INTRINSICS_ELEMENTS: usize = 8;
const MAX_HOT_PIXEL_COORDS: usize = 131_072;

fn read_optional_jstring(env: &mut jni::Env<'_>, text: &JString<'_>) -> String {
    if text.is_null() {
        return String::new();
    }
    match text.try_to_string(env) {
        Ok(val) => val,
        Err(err) => {
            log::debug!("Failed to read optional JNI string: {err}");
            String::new()
        }
    }
}

fn read_int_array_prefix<const N: usize>(
    env: &jni::Env<'_>,
    arr: &JIntArray<'_>,
) -> Option<[i32; N]> {
    if arr.is_null() {
        return None;
    }
    let len = match arr.len(env) {
        Ok(len) => len,
        Err(err) => {
            log::debug!("Failed to query JNI int array length: {err}");
            return None;
        }
    };
    if len < N {
        return None;
    }
    let mut raw = [0_i32; N];
    if let Err(err) = arr.get_region(env, 0, &mut raw) {
        log::debug!("Failed to read JNI int array region: {err}");
        return None;
    }
    Some(raw)
}

fn read_srational_3x3(
    env: &jni::Env<'_>,
    arr: &JIntArray<'_>,
) -> Option<[Srational; SRATIONAL_3X3_COMPONENTS]> {
    let raw = read_int_array_prefix::<SRATIONAL_3X3_INT_LEN>(env, arr)?;
    Some(std::array::from_fn(|idx| {
        let num = raw[idx * 2];
        let den = raw[idx * 2 + 1];
        Srational(num, if den == 0 { 1 } else { den })
    }))
}

fn read_urational_vec3(
    env: &jni::Env<'_>,
    arr: &JIntArray<'_>,
) -> Option<[Urational; URATIONAL_VEC3_COMPONENTS]> {
    let raw = read_int_array_prefix::<URATIONAL_VEC3_INT_LEN>(env, arr)?;
    Some(std::array::from_fn(|idx| {
        let num = u32::try_from(raw[idx * 2].max(0)).unwrap_or(0);
        let den = u32::try_from(raw[idx * 2 + 1].max(1)).unwrap_or(1);
        Urational(num, den)
    }))
}

const DEFAULT_CROP_XYWH_LEN: usize = 4;

fn read_srational_3x3_f32(
    env: &jni::Env<'_>,
    arr: &JIntArray<'_>,
) -> Option<[f32; SRATIONAL_3X3_COMPONENTS]> {
    let rats = read_srational_3x3(env, arr)?;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "f64 rational ratio for 3x3 calibration matrix fits cleanly in f32"
    )]
    let out =
        rats.map(|Srational(n, d)| (f64::from(n) / f64::from(if d == 0 { 1 } else { d })) as f32);
    out.iter().all(|v| v.is_finite()).then_some(out)
}

fn read_urational_vec3_f32(
    env: &jni::Env<'_>,
    arr: &JIntArray<'_>,
) -> Option<[f32; URATIONAL_VEC3_COMPONENTS]> {
    let rats = read_urational_vec3(env, arr)?;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "f64 positive analog-balance rational fits cleanly in f32"
    )]
    let out = rats.map(|Urational(n, d)| (f64::from(n) / f64::from(d.max(1))) as f32);
    out.iter().all(|&v| v.is_finite() && v > 0.0).then_some(out)
}

fn read_default_crop_xywh(
    env: &jni::Env<'_>,
    arr: &JIntArray<'_>,
) -> Option<[u32; DEFAULT_CROP_XYWH_LEN]> {
    let raw = read_int_array_prefix::<DEFAULT_CROP_XYWH_LEN>(env, arr)?;
    let parse_u32 = |val: i32, label: &str| match u32::try_from(val) {
        Ok(parsed) => Some(parsed),
        Err(err) => {
            log::debug!("JNI default_crop {label}={val} negative: {err}");
            None
        }
    };
    let x = parse_u32(raw[0], "x")?;
    let y = parse_u32(raw[1], "y")?;
    let w = parse_u32(raw[2], "width").filter(|&v| v > 0)?;
    let h = parse_u32(raw[3], "height").filter(|&v| v > 0)?;
    Some([x, y, w, h])
}

const fn bayer_cfa_from_android_arrangement(code: i32) -> BayerCfa {
    // Android CameraCharacteristics.SENSOR_INFO_COLOR_FILTER_ARRANGEMENT_*:
    // 0 = RGGB, 1 = GRBG, 2 = GBRG, 3 = BGGR.
    match code {
        1 => BayerCfa::Grbg,
        2 => BayerCfa::Gbrg,
        3 => BayerCfa::Bggr,
        _ => BayerCfa::Rggb,
    }
}

struct SensorRawDngJniArgs<'local> {
    raw_plane_buffer: JByteBuffer<'local>,
    width: jni::sys::jint,
    height: jni::sys::jint,
    row_stride: jni::sys::jint,
    image_format: jni::sys::jint,
    output_path: JString<'local>,
    make: JString<'local>,
    model: JString<'local>,
    unique_camera_model: JString<'local>,
    orientation_exif: jni::sys::jint,
    cfa_arrangement: jni::sys::jint,
    black_levels: JFloatArray<'local>,
    black_levels_are_rggb: jni::sys::jboolean,
    camera_white_level: jni::sys::jint,
    cm1_srational: JIntArray<'local>,
    cm2_srational: JIntArray<'local>,
    fm1_srational: JIntArray<'local>,
    fm2_srational: JIntArray<'local>,
    as_shot_neutral_rational: JIntArray<'local>,
    calib_illum_1: jni::sys::jint,
    calib_illum_2: jni::sys::jint,
    lsm_cols: jni::sys::jint,
    lsm_rows: jni::sys::jint,
    lsm_rggb_gains: JFloatArray<'local>,
    compression_mode: jni::sys::jint,
    capture_time: Option<CaptureTimestamp>,
    acquisition: CaptureAcquisition,
    post_raw_exposure: PostRawExposureMetadata,
    noise_profile_pairs: Option<Vec<f64>>,
    lens_distortion: Option<Vec<f32>>,
    lens_intrinsics: Option<Vec<f32>>,
    hot_pixel_xy_pairs: Option<Vec<i32>>,
    color_calibration: SensorColorCalibration,
}

fn bounded_jni_array_len(raw: Result<usize, jni::errors::Error>, max_len: usize) -> Option<usize> {
    let len = match raw {
        Ok(len) => len,
        Err(err) => {
            log::debug!("Failed to query optional JNI array length: {err}");
            return None;
        }
    };
    let bounded = len.min(max_len);
    (bounded > 0).then_some(bounded)
}

fn read_optional_double_vec(
    env: &jni::Env<'_>,
    arr: &JDoubleArray<'_>,
    max_len: usize,
) -> Option<Vec<f64>> {
    if arr.is_null() {
        return None;
    }
    let len = bounded_jni_array_len(arr.len(env), max_len)?;
    let mut out = vec![0.0_f64; len];
    if let Err(err) = arr.get_region(env, 0, &mut out) {
        log::debug!("Failed to read JNI double array: {err}");
        return None;
    }
    Some(out)
}

fn read_optional_float_vec(
    env: &jni::Env<'_>,
    arr: &JFloatArray<'_>,
    max_len: usize,
) -> Option<Vec<f32>> {
    if arr.is_null() {
        return None;
    }
    let len = bounded_jni_array_len(arr.len(env), max_len)?;
    let mut out = vec![0.0_f32; len];
    if let Err(err) = arr.get_region(env, 0, &mut out) {
        log::debug!("Failed to read JNI float array: {err}");
        return None;
    }
    Some(out)
}

fn read_optional_int_vec(
    env: &jni::Env<'_>,
    arr: &JIntArray<'_>,
    max_len: usize,
) -> Option<Vec<i32>> {
    if arr.is_null() {
        return None;
    }
    let len = bounded_jni_array_len(arr.len(env), max_len)?;
    let mut out = vec![0_i32; len];
    if let Err(err) = arr.get_region(env, 0, &mut out) {
        log::debug!("Failed to read JNI int array: {err}");
        return None;
    }
    Some(out)
}

fn capture_timestamp_from_jni(
    captured_at_epoch_ms: jni::sys::jlong,
    utc_offset_minutes: jni::sys::jint,
) -> Option<CaptureTimestamp> {
    if captured_at_epoch_ms <= 0 {
        return None;
    }
    let clamped = utc_offset_minutes.clamp(
        i32::from(MIN_UTC_OFFSET_MINUTES),
        i32::from(MAX_UTC_OFFSET_MINUTES),
    );
    let offset = i16::try_from(clamped).unwrap_or_default();
    Some(CaptureTimestamp::new(captured_at_epoch_ms, offset))
}

fn extract_direct_plane_slice<'a>(
    env: &jni::Env<'_>,
    args: &SensorRawDngJniArgs<'_>,
) -> Result<&'a [u8], &'static str> {
    if args.raw_plane_buffer.is_null()
        || args.width <= 0
        || args.height <= 0
        || args.row_stride <= 0
    {
        return Err("Invalid sensor RAW plane buffer or dimensions");
    }
    let Ok(ptr) = env.get_direct_buffer_address(&args.raw_plane_buffer) else {
        return Err("Sensor RAW plane ByteBuffer must be a direct buffer");
    };
    let Ok(capacity) = env.get_direct_buffer_capacity(&args.raw_plane_buffer) else {
        return Err("Failed to query sensor RAW DirectByteBuffer capacity");
    };
    if ptr.is_null() || capacity == 0 || capacity > isize::MAX as usize {
        return Err("Empty or invalid sensor RAW plane");
    }
    // SAFETY: `ptr` is non-null, `capacity <= isize::MAX`, and both come from a live Camera2
    // `Image.Plane` DirectByteBuffer held open on the calling thread during this JNI call.
    Ok(unsafe { std::slice::from_raw_parts(ptr, capacity) })
}

fn parse_sensor_black_levels(
    env: &jni::Env<'_>,
    black_levels: &JFloatArray<'_>,
    black_levels_are_rggb: jni::sys::jboolean,
) -> SensorBlackLevels {
    let default_black =
        SensorBlackLevels::CfaQuad([DEFAULT_ANDROID_BLACK_LEVEL; CFA_QUAD_CHANNELS]);
    if black_levels.is_null() {
        return default_black;
    }
    let Ok(len) = black_levels.len(env) else {
        return default_black;
    };
    if len < CFA_QUAD_CHANNELS {
        return default_black;
    }
    let mut vals = [DEFAULT_ANDROID_BLACK_LEVEL; CFA_QUAD_CHANNELS];
    if let Err(err) = black_levels.get_region(env, 0, &mut vals) {
        log::debug!("Failed to read JNI black_levels float array: {err}");
        return default_black;
    }
    if black_levels_are_rggb == jni::sys::JNI_FALSE {
        SensorBlackLevels::CfaQuad(vals)
    } else {
        SensorBlackLevels::RggbChannels(vals)
    }
}

fn parse_lens_shading_gains(
    env: &jni::Env<'_>,
    lsm_cols: jni::sys::jint,
    lsm_rows: jni::sys::jint,
    lsm_rggb_gains: &JFloatArray<'_>,
) -> Option<Vec<f32>> {
    if lsm_rggb_gains.is_null() || lsm_cols <= 0 || lsm_rows <= 0 {
        return None;
    }
    let needed = (lsm_cols.cast_unsigned() as usize)
        .checked_mul(lsm_rows.cast_unsigned() as usize)
        .and_then(|cells| cells.checked_mul(CFA_QUAD_CHANNELS))?;
    let len = match lsm_rggb_gains.len(env) {
        Ok(len) => len,
        Err(err) => {
            log::debug!("Failed to query JNI lens shading array length: {err}");
            return None;
        }
    };
    if needed == 0 || len < needed {
        return None;
    }
    let mut gains = vec![1.0_f32; needed];
    if let Err(err) = lsm_rggb_gains.get_region(env, 0, &mut gains) {
        log::debug!("Failed to read JNI lens shading float array: {err}");
        return None;
    }
    Some(gains)
}

fn parse_exif_orientation(orientation_exif: jni::sys::jint) -> TiffOrientation {
    let Ok(tag) = u16::try_from(orientation_exif) else {
        return TiffOrientation::TopLeft;
    };
    TiffOrientation::from_tag_value(tag).unwrap_or(TiffOrientation::TopLeft)
}

fn optional_u16_tag(code: jni::sys::jint) -> Option<u16> {
    match u16::try_from(code) {
        Ok(val) => Some(val),
        Err(err) => {
            log::debug!("JNI illuminant tag {code} outside u16 range: {err}");
            None
        }
    }
}

fn positive_u32_tag(code: jni::sys::jint) -> Option<u32> {
    match u32::try_from(code) {
        Ok(val) if val > 0 => Some(val),
        Ok(_) => None,
        Err(err) => {
            log::debug!("JNI white level {code} negative: {err}");
            None
        }
    }
}

fn write_sensor_raw_dng_from_jni(
    env: &mut jni::Env<'_>,
    args: &SensorRawDngJniArgs<'_>,
) -> jni::sys::jboolean {
    let plane_slice = match extract_direct_plane_slice(env, args) {
        Ok(slice) => slice,
        Err(msg) => {
            throw_jni_exception!(env, ILLEGAL_ARGUMENT_EXCEPTION, msg);
            return jni::sys::JNI_FALSE;
        }
    };
    let format = match SensorRawFormat::from_android_image_format(args.image_format) {
        Ok(fmt) => fmt,
        Err(err) => {
            throw_jni_exception!(env, ILLEGAL_ARGUMENT_EXCEPTION, err.to_string());
            return jni::sys::JNI_FALSE;
        }
    };
    let out_path_str = read_optional_jstring(env, &args.output_path);
    if out_path_str.is_empty() {
        throw_jni_exception!(env, ILLEGAL_ARGUMENT_EXCEPTION, "DNG outputPath is empty");
        return jni::sys::JNI_FALSE;
    }

    let make_str = read_optional_jstring(env, &args.make);
    let model_str = read_optional_jstring(env, &args.model);
    let unique_str = read_optional_jstring(env, &args.unique_camera_model);
    let parsed_black =
        parse_sensor_black_levels(env, &args.black_levels, args.black_levels_are_rggb);
    let lsm_vec = parse_lens_shading_gains(env, args.lsm_cols, args.lsm_rows, &args.lsm_rggb_gains);

    let meta = SensorDngMetadata {
        make: &make_str,
        model: &model_str,
        unique_camera_model: &unique_str,
        capture_time: args.capture_time,
        acquisition: args.acquisition,
        cfa: bayer_cfa_from_android_arrangement(args.cfa_arrangement),
        orientation: parse_exif_orientation(args.orientation_exif),
        black_levels: parsed_black,
        camera_white_level: positive_u32_tag(args.camera_white_level),
        default_crop: args.color_calibration.default_crop_rect(),
        color_matrix_1: read_srational_3x3(env, &args.cm1_srational),
        color_matrix_2: read_srational_3x3(env, &args.cm2_srational),
        forward_matrix_1: read_srational_3x3(env, &args.fm1_srational),
        forward_matrix_2: read_srational_3x3(env, &args.fm2_srational),
        calibration_illuminant_1: optional_u16_tag(args.calib_illum_1),
        calibration_illuminant_2: optional_u16_tag(args.calib_illum_2),
        as_shot_neutral: read_urational_vec3(env, &args.as_shot_neutral_rational),
        lens_shading: lsm_vec.as_deref().map(|gains| LensShadingGrid {
            cols: args.lsm_cols.cast_unsigned(),
            rows: args.lsm_rows.cast_unsigned(),
            rggb_gains: gains,
        }),
        xmp_packet: None,
        compression: DngCompressionMode::from_code(args.compression_mode),
    };

    let plane = SensorPlaneInput {
        plane_bytes: plane_slice,
        size: PixelSize {
            width: args.width.cast_unsigned(),
            height: args.height.cast_unsigned(),
        },
        row_stride: args.row_stride.cast_unsigned() as usize,
        format,
    };
    write_sensor_dng_to_path(env, &out_path_str, plane, &meta, args)
}

fn remove_partial_dng_file(out_path_str: &str) {
    if let Err(remove_err) = std::fs::remove_file(out_path_str) {
        log::debug!("Failed to remove partial DNG output file {out_path_str}: {remove_err}");
    }
}

fn write_and_sync_sensor_dng(
    file: File,
    plane: SensorPlaneInput<'_>,
    meta: &SensorDngMetadata<'_>,
    args: &SensorRawDngJniArgs<'_>,
) -> Result<(), (&'static jni::strings::JNIStr, String)> {
    let mut writer = BufWriter::with_capacity(DNG_WRITER_BUFFER_BYTES, file);
    let (op1, op3) = encode_hal_calibration_opcodes(args, plane.size);
    let extra_calib = SensorDngOpticalCalibration {
        noise_profile: args.noise_profile_pairs.as_deref(),
        opcode_list_1: op1.as_deref(),
        opcode_list_3: op3.as_deref(),
    };
    write_sensor_raw_dng_with_color_calibration(
        &mut writer,
        plane,
        meta,
        args.post_raw_exposure,
        extra_calib,
        &args.color_calibration,
    )
    .map_err(|err| (ILLEGAL_ARGUMENT_EXCEPTION, err.to_string()))?;
    let file = writer.into_inner().map_err(|err| {
        let flush_err = err.into_error();
        (
            RUNTIME_EXCEPTION,
            format!("Failed to flush DNG output: {flush_err}"),
        )
    })?;
    file.sync_all().map_err(|err| {
        (
            RUNTIME_EXCEPTION,
            format!("Failed to sync DNG output: {err}"),
        )
    })?;
    Ok(())
}

fn write_sensor_dng_to_path(
    env: &mut jni::Env<'_>,
    out_path_str: &str,
    plane: SensorPlaneInput<'_>,
    meta: &SensorDngMetadata<'_>,
    args: &SensorRawDngJniArgs<'_>,
) -> jni::sys::jboolean {
    let file = match File::create(out_path_str) {
        Ok(f) => f,
        Err(err) => {
            throw_jni_exception!(
                env,
                RUNTIME_EXCEPTION,
                format!("Failed to create DNG output file {out_path_str}: {err}")
            );
            return jni::sys::JNI_FALSE;
        }
    };
    if let Err((exc_class, message)) = write_and_sync_sensor_dng(file, plane, meta, args) {
        remove_partial_dng_file(out_path_str);
        log::error!("Failed to write/sync DNG output file {out_path_str}: {message}");
        throw_jni_exception!(env, exc_class, message);
        return jni::sys::JNI_FALSE;
    }
    jni::sys::JNI_TRUE
}

fn encode_hal_calibration_opcodes(
    args: &SensorRawDngJniArgs<'_>,
    size: PixelSize,
) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    let op1 = args
        .hot_pixel_xy_pairs
        .as_deref()
        .and_then(|pts| build_hot_pixel_opcode_list1(pts, size.width, size.height));
    let op3 = args.lens_distortion.as_deref().and_then(|dist| {
        build_camera2_warp_rectilinear_opcode_list3(
            dist,
            args.lens_intrinsics.as_deref().unwrap_or(&[]),
            size.width,
            size.height,
        )
    });
    (op1, op3)
}

/// Canonical V3 sensor DNG writer entrypoint (`writeSensorRawDngV3Native`): forwards
/// `CameraCalibration1/2`, `AnalogBalance`, and `DefaultCrop` `[x, y, width, height]` into `dng_io`.
#[unsafe(export_name = "Java_co_dmnk_filmic_FilmicNativePreviewBridge_writeSensorRawDngV3Native")]
#[must_use]
pub extern "system" fn java_write_sensor_raw_dng_v3_native<'local>(
    mut env: jni::EnvUnowned<'local>,
    _class: JClass<'local>,
    raw_plane_buffer: JByteBuffer<'local>,
    width: jni::sys::jint,
    height: jni::sys::jint,
    row_stride: jni::sys::jint,
    image_format: jni::sys::jint,
    output_path: JString<'local>,
    make: JString<'local>,
    model: JString<'local>,
    unique_camera_model: JString<'local>,
    captured_at_epoch_ms: jni::sys::jlong,
    orientation_exif: jni::sys::jint,
    cfa_arrangement: jni::sys::jint,
    black_levels: JFloatArray<'local>,
    black_levels_are_rggb: jni::sys::jboolean,
    camera_white_level: jni::sys::jint,
    cm1_srational: JIntArray<'local>,
    cm2_srational: JIntArray<'local>,
    calib_mat1_srational: JIntArray<'local>,
    calib_mat2_srational: JIntArray<'local>,
    analog_balance_rational: JIntArray<'local>,
    default_crop_xywh: JIntArray<'local>,
    fm1_srational: JIntArray<'local>,
    fm2_srational: JIntArray<'local>,
    as_shot_neutral_rational: JIntArray<'local>,
    calib_illum_1: jni::sys::jint,
    calib_illum_2: jni::sys::jint,
    lsm_cols: jni::sys::jint,
    lsm_rows: jni::sys::jint,
    lsm_rggb_gains: JFloatArray<'local>,
    compression_mode: jni::sys::jint,
    utc_offset_minutes: jni::sys::jint,
    exposure_time_ns: jni::sys::jlong,
    sensitivity_iso: jni::sys::jint,
    post_raw_sensitivity_boost: jni::sys::jint,
    f_number: jni::sys::jfloat,
    focal_length_mm: jni::sys::jfloat,
    sensor_diagonal_mm: jni::sys::jfloat,
    noise_profile_pairs: JDoubleArray<'local>,
    lens_distortion: JFloatArray<'local>,
    lens_intrinsics: JFloatArray<'local>,
    hot_pixel_xy_pairs: JIntArray<'local>,
) -> jni::sys::jboolean {
    jni_boundary!(env, jni::sys::JNI_FALSE, {
        let noise_vec =
            read_optional_double_vec(env, &noise_profile_pairs, MAX_NOISE_PROFILE_ELEMENTS);
        let dist_vec = read_optional_float_vec(env, &lens_distortion, MAX_LENS_DISTORTION_ELEMENTS);
        let intr_vec = read_optional_float_vec(env, &lens_intrinsics, MAX_LENS_INTRINSICS_ELEMENTS);
        let hot_vec = read_optional_int_vec(env, &hot_pixel_xy_pairs, MAX_HOT_PIXEL_COORDS);
        let color_calibration = SensorColorCalibration {
            camera_calibration_1: read_srational_3x3_f32(env, &calib_mat1_srational),
            camera_calibration_2: read_srational_3x3_f32(env, &calib_mat2_srational),
            analog_balance: read_urational_vec3_f32(env, &analog_balance_rational),
            default_crop: read_default_crop_xywh(env, &default_crop_xywh),
        };
        let args = SensorRawDngJniArgs {
            raw_plane_buffer,
            width,
            height,
            row_stride,
            image_format,
            output_path,
            make,
            model,
            unique_camera_model,
            orientation_exif,
            cfa_arrangement,
            black_levels,
            black_levels_are_rggb,
            camera_white_level,
            cm1_srational,
            cm2_srational,
            fm1_srational,
            fm2_srational,
            as_shot_neutral_rational,
            calib_illum_1,
            calib_illum_2,
            lsm_cols,
            lsm_rows,
            lsm_rggb_gains,
            compression_mode,
            capture_time: capture_timestamp_from_jni(captured_at_epoch_ms, utc_offset_minutes),
            acquisition: CaptureAcquisition::from_camera_values(
                utc_offset_minutes,
                exposure_time_ns,
                sensitivity_iso,
                f_number,
                focal_length_mm,
                sensor_diagonal_mm,
            ),
            post_raw_exposure: PostRawExposureMetadata::from_effective_iso_and_post_raw_boost(
                sensitivity_iso,
                post_raw_sensitivity_boost,
            ),
            noise_profile_pairs: noise_vec,
            lens_distortion: dist_vec,
            lens_intrinsics: intr_vec,
            hot_pixel_xy_pairs: hot_vec,
            color_calibration,
        };
        write_sensor_raw_dng_from_jni(env, &args)
    })
}
