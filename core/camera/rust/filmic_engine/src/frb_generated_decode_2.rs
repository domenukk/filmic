use super::*;

impl SseDecode for crate::capture::view_transform::SensorRegion {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_left = <u32>::sse_decode(deserializer);
        let mut var_top = <u32>::sse_decode(deserializer);
        let mut var_right = <u32>::sse_decode(deserializer);
        let mut var_bottom = <u32>::sse_decode(deserializer);
        let mut var_centerX = <u32>::sse_decode(deserializer);
        let mut var_centerY = <u32>::sse_decode(deserializer);
        let mut var_normX = <f32>::sse_decode(deserializer);
        let mut var_normY = <f32>::sse_decode(deserializer);
        return crate::capture::view_transform::SensorRegion {
            left: var_left,
            top: var_top,
            right: var_right,
            bottom: var_bottom,
            center_x: var_centerX,
            center_y: var_centerY,
            norm_x: var_normX,
            norm_y: var_normY,
        };
    }
}

impl SseDecode for crate::scopes::SyntheticScenePreset {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::scopes::SyntheticScenePreset::ColorCheckerStudio,
            1 => crate::scopes::SyntheticScenePreset::NeonNightStreet,
            2 => crate::scopes::SyntheticScenePreset::GoldenHourPortrait,
            3 => crate::scopes::SyntheticScenePreset::HighContrastArchitecture,
            4 => crate::scopes::SyntheticScenePreset::MonochromeStillLife,
            _ => unreachable!("Invalid variant for SyntheticScenePreset: {}", inner),
        };
    }
}

impl SseDecode for crate::capture::transform::TiffOrientation {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::capture::transform::TiffOrientation::TopLeft,
            1 => crate::capture::transform::TiffOrientation::TopRight,
            2 => crate::capture::transform::TiffOrientation::BottomRight,
            3 => crate::capture::transform::TiffOrientation::BottomLeft,
            4 => crate::capture::transform::TiffOrientation::LeftTop,
            5 => crate::capture::transform::TiffOrientation::RightTop,
            6 => crate::capture::transform::TiffOrientation::RightBottom,
            7 => crate::capture::transform::TiffOrientation::LeftBottom,
            _ => unreachable!("Invalid variant for TiffOrientation: {}", inner),
        };
    }
}

impl SseDecode for crate::presets::ToneCurveSamples {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_xAxis = <Vec<f32>>::sse_decode(deserializer);
        let mut var_masterLuma = <Vec<f32>>::sse_decode(deserializer);
        let mut var_red = <Vec<f32>>::sse_decode(deserializer);
        let mut var_green = <Vec<f32>>::sse_decode(deserializer);
        let mut var_blue = <Vec<f32>>::sse_decode(deserializer);
        return crate::presets::ToneCurveSamples {
            x_axis: var_xAxis,
            master_luma: var_masterLuma,
            red: var_red,
            green: var_green,
            blue: var_blue,
        };
    }
}

impl SseDecode for u16 {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        deserializer.cursor.read_u16::<NativeEndian>().unwrap()
    }
}

impl SseDecode for u32 {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        deserializer.cursor.read_u32::<NativeEndian>().unwrap()
    }
}

impl SseDecode for u64 {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        deserializer.cursor.read_u64::<NativeEndian>().unwrap()
    }
}

impl SseDecode for u8 {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        deserializer.cursor.read_u8().unwrap()
    }
}

impl SseDecode for () {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {}
}

impl SseDecode for crate::capture::view_transform::ViewPoint {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_xNorm = <f32>::sse_decode(deserializer);
        let mut var_yNorm = <f32>::sse_decode(deserializer);
        return crate::capture::view_transform::ViewPoint {
            x_norm: var_xNorm,
            y_norm: var_yNorm,
        };
    }
}

impl SseDecode for crate::capture::view_transform::ViewTransform {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_viewportWidth = <f32>::sse_decode(deserializer);
        let mut var_viewportHeight = <f32>::sse_decode(deserializer);
        let mut var_sensorWidth = <u32>::sse_decode(deserializer);
        let mut var_sensorHeight = <u32>::sse_decode(deserializer);
        let mut var_fit = <crate::capture::view_transform::PreviewFit>::sse_decode(deserializer);
        let mut var_cropFactor = <f32>::sse_decode(deserializer);
        let mut var_aspect = <crate::capture::finishing::AspectFrame>::sse_decode(deserializer);
        let mut var_sensorOrientationDegrees = <i32>::sse_decode(deserializer);
        let mut var_lensFacing =
            <crate::capture::orientation::LensFacing>::sse_decode(deserializer);
        let mut var_captureOrientation =
            <crate::capture::orientation::CaptureOrientation>::sse_decode(deserializer);
        let mut var_regionHalfSizeNorm = <f32>::sse_decode(deserializer);
        return crate::capture::view_transform::ViewTransform {
            viewport_width: var_viewportWidth,
            viewport_height: var_viewportHeight,
            sensor_width: var_sensorWidth,
            sensor_height: var_sensorHeight,
            fit: var_fit,
            crop_factor: var_cropFactor,
            aspect: var_aspect,
            sensor_orientation_degrees: var_sensorOrientationDegrees,
            lens_facing: var_lensFacing,
            capture_orientation: var_captureOrientation,
            region_half_size_norm: var_regionHalfSizeNorm,
        };
    }
}

impl SseDecode for crate::scopes::WaveformColumn {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_xNorm = <f32>::sse_decode(deserializer);
        let mut var_minIre = <f32>::sse_decode(deserializer);
        let mut var_p10Ire = <f32>::sse_decode(deserializer);
        let mut var_medianIre = <f32>::sse_decode(deserializer);
        let mut var_p90Ire = <f32>::sse_decode(deserializer);
        let mut var_maxIre = <f32>::sse_decode(deserializer);
        let mut var_meanRIre = <f32>::sse_decode(deserializer);
        let mut var_meanGIre = <f32>::sse_decode(deserializer);
        let mut var_meanBIre = <f32>::sse_decode(deserializer);
        return crate::scopes::WaveformColumn {
            x_norm: var_xNorm,
            min_ire: var_minIre,
            p10_ire: var_p10Ire,
            median_ire: var_medianIre,
            p90_ire: var_p90Ire,
            max_ire: var_maxIre,
            mean_r_ire: var_meanRIre,
            mean_g_ire: var_meanGIre,
            mean_b_ire: var_meanBIre,
        };
    }
}

pub(super) fn pde_ffi_dispatcher_primary_impl(
    func_id: i32,
    port: flutter_rust_bridge::for_generated::MessagePort,
    ptr: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len: i32,
    data_len: i32,
) {
    // Codec=Pde (Serialization + dispatch), see doc to use other codecs
    match func_id {
        9 => {
            wire__crate__api__capture__develop_capture_file_impl(port, ptr, rust_vec_len, data_len)
        }
        28 => wire__crate__api__capture__merge_and_develop_burst_dng_files_impl(
            port,
            ptr,
            rust_vec_len,
            data_len,
        ),
        _ => unreachable!(),
    }
}

pub(super) fn pde_ffi_dispatcher_sync_impl(
    func_id: i32,
    ptr: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len: i32,
    data_len: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    // Codec=Pde (Serialization + dispatch), see doc to use other codecs
    match func_id {
        1 => wire__crate__api__capture__apply_roll_character_impl(ptr, rust_vec_len, data_len),
        2 => wire__crate__api__manifest__build_developed_frame_manifest_impl(
            ptr,
            rust_vec_len,
            data_len,
        ),
        3 => wire__crate__api__calculate_frame_awb_impl(ptr, rust_vec_len, data_len),
        4 => wire__crate__api__compute_live_scopes_impl(ptr, rust_vec_len, data_len),
        5 => wire__crate__api__manifest__decode_developed_frame_manifest_impl(
            ptr,
            rust_vec_len,
            data_len,
        ),
        6 => wire__crate__api__decode_recipe_deep_link_impl(ptr, rust_vec_len, data_len),
        7 => wire__crate__api__deserialize_recipe_from_json_impl(ptr, rust_vec_len, data_len),
        8 => wire__crate__api__develop_bayer_raw_bytes_impl(ptr, rust_vec_len, data_len),
        10 => wire__crate__api__develop_dng_bytes_impl(ptr, rust_vec_len, data_len),
        11 => wire__crate__api__develop_encoded_image_bytes_impl(ptr, rust_vec_len, data_len),
        12 => wire__crate__api__develop_rgb_image_impl(ptr, rust_vec_len, data_len),
        13 => wire__crate__api__capture__dng_tiff_orientation_impl(ptr, rust_vec_len, data_len),
        14 => wire__crate__api__manifest__encode_developed_frame_manifest_impl(
            ptr,
            rust_vec_len,
            data_len,
        ),
        15 => wire__crate__api__encode_recipe_deep_link_impl(ptr, rust_vec_len, data_len),
        16 => wire__crate__api__evaluate_recipe_tone_curves_impl(ptr, rust_vec_len, data_len),
        17 => wire__crate__api__capture__export_aces_cct_look_cube_lut_impl(
            ptr,
            rust_vec_len,
            data_len,
        ),
        18 => wire__crate__api__export_synthetic_raw_dng_impl(ptr, rust_vec_len, data_len),
        19 => wire__crate__api__capture__extract_recipe_from_photo_bytes_impl(
            ptr,
            rust_vec_len,
            data_len,
        ),
        20 => wire__crate__api__filmic_engine_info_impl(ptr, rust_vec_len, data_len),
        21 => wire__crate__api__get_active_engine_recipe_impl(ptr, rust_vec_len, data_len),
        22 => wire__crate__api__get_default_recipe_impl(ptr, rust_vec_len, data_len),
        23 => wire__crate__api__get_film_stock_presets_impl(ptr, rust_vec_len, data_len),
        24 => wire__crate__api__get_preset_by_id_impl(ptr, rust_vec_len, data_len),
        25 => wire__crate__api__capture__import_recipe_from_photo_path_impl(
            ptr,
            rust_vec_len,
            data_len,
        ),
        26 => wire__crate__api__inspect_raw_dng_bytes_impl(ptr, rust_vec_len, data_len),
        27 => wire__crate__api__capture__map_view_point_to_sensor_impl(ptr, rust_vec_len, data_len),
        29 => wire__crate__api__merge_and_develop_burst_raw_impl(ptr, rust_vec_len, data_len),
        30 => wire__crate__api__parse_custom_cube_lut_impl(ptr, rust_vec_len, data_len),
        31 => wire__crate__api__capture__plan_capture_framing_impl(ptr, rust_vec_len, data_len),
        32 => wire__crate__api__render_live_viewfinder_frame_impl(ptr, rust_vec_len, data_len),
        33 => {
            wire__crate__api__capture__resolve_capture_orientation_impl(ptr, rust_vec_len, data_len)
        }
        34 => wire__crate__api__capture__route_lens_impl(ptr, rust_vec_len, data_len),
        35 => wire__crate__api__sanitize_recipe_impl(ptr, rust_vec_len, data_len),
        36 => wire__crate__api__serialize_recipe_to_json_impl(ptr, rust_vec_len, data_len),
        37 => wire__crate__api__set_active_engine_recipe_impl(ptr, rust_vec_len, data_len),
        38 => wire__crate__api__video__develop_log_video_frame_impl(ptr, rust_vec_len, data_len),
        _ => unreachable!(),
    }
}

impl SseDecode for crate::api::video::HardwareLogSource {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let inner = <i32>::sse_decode(deserializer);
        match inner {
            0 => crate::api::video::HardwareLogSource::None,
            1 => crate::api::video::HardwareLogSource::AppleLog,
            2 => crate::api::video::HardwareLogSource::Hlg10,
            3 => crate::api::video::HardwareLogSource::FilmicLogFromRaw,
            _ => unreachable!("Invalid variant for HardwareLogSource: {}", inner),
        }
    }
}

