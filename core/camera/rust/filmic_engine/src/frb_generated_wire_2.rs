use super::*;

pub(crate) fn wire__crate__api__capture__merge_and_develop_burst_dng_files_impl(
    port_: flutter_rust_bridge::for_generated::MessagePort,
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_normal::<flutter_rust_bridge::for_generated::SseCodec, _, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "merge_and_develop_burst_dng_files",
            port: Some(port_),
            mode: flutter_rust_bridge::for_generated::FfiCallMode::Normal,
        },
        move || {
            // SAFETY: ptr_, rust_vec_len_, and data_len_ are valid SSE wire buffer parameters passed across FFI by flutter_rust_bridge.
            let message = unsafe {
                flutter_rust_bridge::for_generated::Dart2RustMessageSse::from_wire(
                    ptr_,
                    rust_vec_len_,
                    data_len_,
                )
            };
            let mut deserializer =
                flutter_rust_bridge::for_generated::SseDeserializer::new(message);
            let api_input_paths = <Vec<String>>::sse_decode(&mut deserializer);
            let api_output_jpeg_path = <String>::sse_decode(&mut deserializer);
            let api_output_dng_path = <Option<String>>::sse_decode(&mut deserializer);
            let api_recipe = <crate::recipe::FilmRecipe>::sse_decode(&mut deserializer);
            let api_stock_id = <Option<crate::presets::FilmStockId>>::sse_decode(&mut deserializer);
            let api_finishing =
                <crate::capture::finishing::CaptureFinishing>::sse_decode(&mut deserializer);
            let api_jpeg_quality = <u8>::sse_decode(&mut deserializer);
            deserializer.end();
            move |context| {
                transform_result_sse::<_, crate::capture::error::CaptureError>((move || {
                    let output_ok = crate::api::capture::merge_and_develop_burst_dng_files(
                        api_input_paths,
                        api_output_jpeg_path,
                        api_output_dng_path,
                        api_recipe,
                        api_stock_id,
                        api_finishing,
                        api_jpeg_quality,
                    )?;
                    Ok(output_ok)
                })())
            }
        },
    )
}
pub(crate) fn wire__crate__api__merge_and_develop_burst_raw_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "merge_and_develop_burst_raw",
            port: None,
            mode: flutter_rust_bridge::for_generated::FfiCallMode::Sync,
        },
        move || {
            // SAFETY: ptr_, rust_vec_len_, and data_len_ are valid SSE wire buffer parameters passed across FFI by flutter_rust_bridge.
            let message = unsafe {
                flutter_rust_bridge::for_generated::Dart2RustMessageSse::from_wire(
                    ptr_,
                    rust_vec_len_,
                    data_len_,
                )
            };
            let mut deserializer =
                flutter_rust_bridge::for_generated::SseDeserializer::new(message);
            let api_frames = <Vec<Vec<u8>>>::sse_decode(&mut deserializer);
            let api_width = <u32>::sse_decode(&mut deserializer);
            let api_height = <u32>::sse_decode(&mut deserializer);
            let api_recipe = <crate::recipe::FilmRecipe>::sse_decode(&mut deserializer);
            let api_stock_id = <Option<crate::presets::FilmStockId>>::sse_decode(&mut deserializer);
            let api_jpeg_quality = <u8>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::merge_and_develop_burst_raw(
                    api_frames,
                    api_width,
                    api_height,
                    api_recipe,
                    api_stock_id,
                    api_jpeg_quality,
                )?;
                Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__parse_custom_cube_lut_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "parse_custom_cube_lut",
            port: None,
            mode: flutter_rust_bridge::for_generated::FfiCallMode::Sync,
        },
        move || {
            // SAFETY: ptr_, rust_vec_len_, and data_len_ are valid SSE wire buffer parameters passed across FFI by flutter_rust_bridge.
            let message = unsafe {
                flutter_rust_bridge::for_generated::Dart2RustMessageSse::from_wire(
                    ptr_,
                    rust_vec_len_,
                    data_len_,
                )
            };
            let mut deserializer =
                flutter_rust_bridge::for_generated::SseDeserializer::new(message);
            let api_cube_text = <String>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::parse_custom_cube_lut(api_cube_text)?;
                Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__capture__plan_capture_framing_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "plan_capture_framing",
            port: None,
            mode: flutter_rust_bridge::for_generated::FfiCallMode::Sync,
        },
        move || {
            // SAFETY: ptr_, rust_vec_len_, and data_len_ are valid SSE wire buffer parameters passed across FFI by flutter_rust_bridge.
            let message = unsafe {
                flutter_rust_bridge::for_generated::Dart2RustMessageSse::from_wire(
                    ptr_,
                    rust_vec_len_,
                    data_len_,
                )
            };
            let mut deserializer =
                flutter_rust_bridge::for_generated::SseDeserializer::new(message);
            let api_sensor_width = <u32>::sse_decode(&mut deserializer);
            let api_sensor_height = <u32>::sse_decode(&mut deserializer);
            let api_finishing =
                <crate::capture::finishing::CaptureFinishing>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, crate::capture::error::CaptureError>((move || {
                let output_ok = crate::api::capture::plan_capture_framing(
                    api_sensor_width,
                    api_sensor_height,
                    api_finishing,
                )?;
                Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__render_live_viewfinder_frame_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "render_live_viewfinder_frame",
            port: None,
            mode: flutter_rust_bridge::for_generated::FfiCallMode::Sync,
        },
        move || {
            // SAFETY: ptr_, rust_vec_len_, and data_len_ are valid SSE wire buffer parameters passed across FFI by flutter_rust_bridge.
            let message = unsafe {
                flutter_rust_bridge::for_generated::Dart2RustMessageSse::from_wire(
                    ptr_,
                    rust_vec_len_,
                    data_len_,
                )
            };
            let mut deserializer =
                flutter_rust_bridge::for_generated::SseDeserializer::new(message);
            let api_scene = <crate::scopes::SyntheticScenePreset>::sse_decode(&mut deserializer);
            let api_width = <u32>::sse_decode(&mut deserializer);
            let api_height = <u32>::sse_decode(&mut deserializer);
            let api_recipe = <crate::recipe::FilmRecipe>::sse_decode(&mut deserializer);
            let api_stock_id = <Option<crate::presets::FilmStockId>>::sse_decode(&mut deserializer);
            let api_iso = <u32>::sse_decode(&mut deserializer);
            let api_shutter_speed_s = <f32>::sse_decode(&mut deserializer);
            let api_focus_distance_m = <f32>::sse_decode(&mut deserializer);
            let api_time_sec = <f32>::sse_decode(&mut deserializer);
            let api_use_bayer_raw_pipeline = <bool>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::render_live_viewfinder_frame(
                    api_scene,
                    api_width,
                    api_height,
                    api_recipe,
                    api_stock_id,
                    api_iso,
                    api_shutter_speed_s,
                    api_focus_distance_m,
                    api_time_sec,
                    api_use_bayer_raw_pipeline,
                )?;
                Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__capture__resolve_capture_orientation_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "resolve_capture_orientation",
            port: None,
            mode: flutter_rust_bridge::for_generated::FfiCallMode::Sync,
        },
        move || {
            // SAFETY: ptr_, rust_vec_len_, and data_len_ are valid SSE wire buffer parameters passed across FFI by flutter_rust_bridge.
            let message = unsafe {
                flutter_rust_bridge::for_generated::Dart2RustMessageSse::from_wire(
                    ptr_,
                    rust_vec_len_,
                    data_len_,
                )
            };
            let mut deserializer =
                flutter_rust_bridge::for_generated::SseDeserializer::new(message);
            let api_gravity =
                <crate::capture::orientation::GravityVector>::sse_decode(&mut deserializer);
            let api_previous =
                <crate::capture::orientation::CaptureOrientation>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Result::<_, ()>::Ok(
                    crate::api::capture::resolve_capture_orientation(api_gravity, api_previous),
                )?;
                Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__capture__route_lens_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "route_lens",
            port: None,
            mode: flutter_rust_bridge::for_generated::FfiCallMode::Sync,
        },
        move || {
            // SAFETY: ptr_, rust_vec_len_, and data_len_ are valid SSE wire buffer parameters passed across FFI by flutter_rust_bridge.
            let message = unsafe {
                flutter_rust_bridge::for_generated::Dart2RustMessageSse::from_wire(
                    ptr_,
                    rust_vec_len_,
                    data_len_,
                )
            };
            let mut deserializer =
                flutter_rust_bridge::for_generated::SseDeserializer::new(message);
            let api_target_focal_mm = <f32>::sse_decode(&mut deserializer);
            let api_cameras =
                <Vec<crate::capture::lens::PhysicalCamera>>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, crate::capture::error::CaptureError>((move || {
                let output_ok = crate::api::capture::route_lens(api_target_focal_mm, api_cameras)?;
                Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__sanitize_recipe_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "sanitize_recipe",
            port: None,
            mode: flutter_rust_bridge::for_generated::FfiCallMode::Sync,
        },
        move || {
            // SAFETY: ptr_, rust_vec_len_, and data_len_ are valid SSE wire buffer parameters passed across FFI by flutter_rust_bridge.
            let message = unsafe {
                flutter_rust_bridge::for_generated::Dart2RustMessageSse::from_wire(
                    ptr_,
                    rust_vec_len_,
                    data_len_,
                )
            };
            let mut deserializer =
                flutter_rust_bridge::for_generated::SseDeserializer::new(message);
            let api_recipe = <crate::recipe::FilmRecipe>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Result::<_, ()>::Ok(crate::api::sanitize_recipe(api_recipe))?;
                Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__serialize_recipe_to_json_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "serialize_recipe_to_json",
            port: None,
            mode: flutter_rust_bridge::for_generated::FfiCallMode::Sync,
        },
        move || {
            // SAFETY: ptr_, rust_vec_len_, and data_len_ are valid SSE wire buffer parameters passed across FFI by flutter_rust_bridge.
            let message = unsafe {
                flutter_rust_bridge::for_generated::Dart2RustMessageSse::from_wire(
                    ptr_,
                    rust_vec_len_,
                    data_len_,
                )
            };
            let mut deserializer =
                flutter_rust_bridge::for_generated::SseDeserializer::new(message);
            let api_recipe = <crate::recipe::FilmRecipe>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::serialize_recipe_to_json(api_recipe)?;
                Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__set_active_engine_recipe_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "set_active_engine_recipe",
            port: None,
            mode: flutter_rust_bridge::for_generated::FfiCallMode::Sync,
        },
        move || {
            // SAFETY: ptr_, rust_vec_len_, and data_len_ are valid SSE wire buffer parameters passed across FFI by flutter_rust_bridge.
            let message = unsafe {
                flutter_rust_bridge::for_generated::Dart2RustMessageSse::from_wire(
                    ptr_,
                    rust_vec_len_,
                    data_len_,
                )
            };
            let mut deserializer =
                flutter_rust_bridge::for_generated::SseDeserializer::new(message);
            let api_recipe = <crate::recipe::FilmRecipe>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok =
                    Result::<_, ()>::Ok(crate::api::set_active_engine_recipe(api_recipe))?;
                Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__video__develop_log_video_frame_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "develop_log_video_frame",
            port: None,
            mode: flutter_rust_bridge::for_generated::FfiCallMode::Sync,
        },
        move || {
            // SAFETY: ptr_, rust_vec_len_, and data_len_ are valid SSE wire buffer parameters passed across FFI by flutter_rust_bridge.
            let message = unsafe {
                flutter_rust_bridge::for_generated::Dart2RustMessageSse::from_wire(
                    ptr_,
                    rust_vec_len_,
                    data_len_,
                )
            };
            let mut deserializer =
                flutter_rust_bridge::for_generated::SseDeserializer::new(message);
            let api_log_frame_10bit = <Vec<u16>>::sse_decode(&mut deserializer);
            let api_width = <u32>::sse_decode(&mut deserializer);
            let api_height = <u32>::sse_decode(&mut deserializer);
            let api_recipe = <crate::recipe::FilmRecipe>::sse_decode(&mut deserializer);
            let api_source = <crate::api::video::HardwareLogSource>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::video::develop_log_video_frame(
                    api_log_frame_10bit,
                    api_width,
                    api_height,
                    api_recipe,
                    api_source,
                )
                .map_err(|e| e.to_string())?;
                Ok(output_ok)
            })())
        },
    )
}

