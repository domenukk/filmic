use super::*;

pub(crate) fn wire__crate__api__filmic_engine_info_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "filmic_engine_info",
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
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(crate::api::filmic_engine_info())?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__grading_tools__fit_cube_lut_from_before_after_photos_impl(
    port_: flutter_rust_bridge::for_generated::MessagePort,
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_normal::<flutter_rust_bridge::for_generated::SseCodec, _, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "fit_cube_lut_from_before_after_photos",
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
            let api_before_bytes = <Vec<u8>>::sse_decode(&mut deserializer);
            let api_after_bytes = <Vec<u8>>::sse_decode(&mut deserializer);
            let api_title = <String>::sse_decode(&mut deserializer);
            deserializer.end();
            move |context| {
                transform_result_sse::<_, String>((move || {
                    let output_ok =
                        crate::api::grading_tools::fit_cube_lut_from_before_after_photos(
                            api_before_bytes,
                            api_after_bytes,
                            api_title,
                        )?;
                    std::result::Result::Ok(output_ok)
                })())
            }
        },
    )
}
pub(crate) fn wire__crate__api__capture__format_fmc_capture_stem_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "format_fmc_capture_stem",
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
            let api_timestamp = <crate::capture::exif_xmp::timestamp::CaptureTimestamp>::sse_decode(
                &mut deserializer,
            );
            let api_sequence = <u32>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(crate::api::capture::format_fmc_capture_stem(
                    api_timestamp,
                    api_sequence,
                ))?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__capture__metadata_edit__format_gps_dms_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "format_gps_dms",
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
            let api_latitude = <f64>::sse_decode(&mut deserializer);
            let api_longitude = <f64>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(crate::api::capture::metadata_edit::format_gps_dms(
                    api_latitude,
                    api_longitude,
                ))?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__capture__metadata_edit__format_gps_dms_with_altitude_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "format_gps_dms_with_altitude",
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
            let api_latitude = <f64>::sse_decode(&mut deserializer);
            let api_longitude = <f64>::sse_decode(&mut deserializer);
            let api_altitude_m = <Option<f64>>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(
                    crate::api::capture::metadata_edit::format_gps_dms_with_altitude(
                        api_latitude,
                        api_longitude,
                        api_altitude_m,
                    ),
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__capture__metadata_edit__format_gps_iso6709_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "format_gps_iso6709",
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
            let api_latitude = <f64>::sse_decode(&mut deserializer);
            let api_longitude = <f64>::sse_decode(&mut deserializer);
            let api_altitude_m = <Option<f64>>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok =
                    Ok::<_, ()>(crate::api::capture::metadata_edit::format_gps_iso6709(
                        api_latitude,
                        api_longitude,
                        api_altitude_m,
                    ))?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__get_active_engine_recipe_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "get_active_engine_recipe",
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
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(crate::api::get_active_engine_recipe())?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__get_default_recipe_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "get_default_recipe",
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
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(crate::api::get_default_recipe())?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__get_film_stock_presets_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "get_film_stock_presets",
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
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(crate::api::get_film_stock_presets())?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__get_preset_by_id_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "get_preset_by_id",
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
            let api_stock_id = <crate::presets::FilmStockId>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(crate::api::get_preset_by_id(api_stock_id))?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__dng_preview_session__grade_dng_preview_session_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "grade_dng_preview_session",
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
            let api_session_id = <u64>::sse_decode(&mut deserializer);
            let api_recipe = <crate::recipe::FilmRecipe>::sse_decode(&mut deserializer);
            let api_stock_id = <Option<crate::presets::FilmStockId>>::sse_decode(&mut deserializer);
            let api_jpeg_quality = <u8>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::dng_preview_session::grade_dng_preview_session(
                    api_session_id,
                    api_recipe,
                    api_stock_id,
                    api_jpeg_quality,
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__dng_preview_session__grade_dng_preview_session_with_lod_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "grade_dng_preview_session_with_lod",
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
            let api_session_id = <u64>::sse_decode(&mut deserializer);
            let api_recipe = <crate::recipe::FilmRecipe>::sse_decode(&mut deserializer);
            let api_stock_id = <Option<crate::presets::FilmStockId>>::sse_decode(&mut deserializer);
            let api_jpeg_quality = <u8>::sse_decode(&mut deserializer);
            let api_scrub_max_long_edge = <u32>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok =
                    crate::api::dng_preview_session::grade_dng_preview_session_with_lod(
                        api_session_id,
                        api_recipe,
                        api_stock_id,
                        api_jpeg_quality,
                        api_scrub_max_long_edge,
                    )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__capture__import_recipe_from_photo_path_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "import_recipe_from_photo_path",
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
            let api_path = <String>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, crate::capture::error::CaptureError>((move || {
                let output_ok = crate::api::capture::import_recipe_from_photo_path(&api_path)?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__framing_and_limits__inject_jpeg_border_comment_for_frame_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "inject_jpeg_border_comment_for_frame",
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
            let api_jpeg_bytes = <Vec<u8>>::sse_decode(&mut deserializer);
            let api_stock_name = <String>::sse_decode(&mut deserializer);
            let api_roll_number = <u32>::sse_decode(&mut deserializer);
            let api_dx_frame_label = <String>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(
                    crate::api::framing_and_limits::inject_jpeg_border_comment_for_frame(
                        api_jpeg_bytes,
                        api_stock_name,
                        api_roll_number,
                        api_dx_frame_label,
                    ),
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__capture__metadata_edit__inspect_encoded_image_header_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "inspect_encoded_image_header",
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
            let api_photo_bytes = <Vec<u8>>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(
                    crate::api::capture::metadata_edit::inspect_encoded_image_header(
                        api_photo_bytes,
                    ),
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__capture__metadata_edit__inspect_photo_exif_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "inspect_photo_exif",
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
            let api_photo_bytes = <Vec<u8>>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(
                    crate::api::capture::metadata_edit::inspect_photo_exif(api_photo_bytes),
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__inspect_raw_dng_bytes_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "inspect_raw_dng_bytes",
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
            let api_dng_bytes = <Vec<u8>>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::inspect_raw_dng_bytes(api_dng_bytes)?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__video__lerp_film_recipe_with_easing_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "lerp_film_recipe_with_easing",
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
            let api_from = <crate::recipe::FilmRecipe>::sse_decode(&mut deserializer);
            let api_to = <crate::recipe::FilmRecipe>::sse_decode(&mut deserializer);
            let api_t = <f32>::sse_decode(&mut deserializer);
            let api_easing =
                <crate::video_pipeline::keyframes::KeyframeEasing>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(crate::api::video::lerp_film_recipe_with_easing(
                    api_from, api_to, api_t, api_easing,
                ))?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__viewfinder__lock_af_subject_tracker_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "lock_af_subject_tracker",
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
            let api_rgb_bytes = <Vec<u8>>::sse_decode(&mut deserializer);
            let api_request =
                <crate::api::viewfinder::AfSubjectLockRequest>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(crate::api::viewfinder::lock_af_subject_tracker(
                    api_rgb_bytes,
                    api_request,
                ))?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__capture__map_view_point_to_sensor_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "map_view_point_to_sensor",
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
            let api_point =
                <crate::capture::view_transform::ViewPoint>::sse_decode(&mut deserializer);
            let api_transform =
                <crate::capture::view_transform::ViewTransform>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, crate::capture::error::CaptureError>((move || {
                let output_ok =
                    crate::api::capture::map_view_point_to_sensor(api_point, api_transform)?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__capture__merge_and_develop_burst_dng_files_with_delivery_impl(
    port_: flutter_rust_bridge::for_generated::MessagePort,
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_normal::<flutter_rust_bridge::for_generated::SseCodec, _, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "merge_and_develop_burst_dng_files_with_delivery",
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
            let api_output_photo_path = <String>::sse_decode(&mut deserializer);
            let api_output_dng_path = <Option<String>>::sse_decode(&mut deserializer);
            let api_recipe = <crate::recipe::FilmRecipe>::sse_decode(&mut deserializer);
            let api_stock_id = <Option<crate::presets::FilmStockId>>::sse_decode(&mut deserializer);
            let api_finishing =
                <crate::capture::finishing::CaptureFinishing>::sse_decode(&mut deserializer);
            let api_delivery =
                <crate::api::capture::CaptureDeliveryOptions>::sse_decode(&mut deserializer);
            deserializer.end();
            move |context| {
                transform_result_sse::<_, crate::capture::error::CaptureError>((move || {
                    let output_ok =
                        crate::api::capture::merge_and_develop_burst_dng_files_with_delivery(
                            api_input_paths,
                            api_output_photo_path,
                            api_output_dng_path,
                            api_recipe,
                            api_stock_id,
                            api_finishing,
                            api_delivery,
                        )?;
                    std::result::Result::Ok(output_ok)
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
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__merge_and_develop_burst_raw_with_format_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "merge_and_develop_burst_raw_with_format",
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
            let api_format = <crate::color_science::photo_encoder::PhotoDeliveryFormat>::sse_decode(
                &mut deserializer,
            );
            let api_quality = <u8>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::merge_and_develop_burst_raw_with_format(
                    api_frames,
                    api_width,
                    api_height,
                    api_recipe,
                    api_stock_id,
                    api_format,
                    api_quality,
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__ssot_recipe__edit_doc_api__merge_recipes_selective_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "merge_recipes_selective",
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
            let api_target = <crate::recipe::FilmRecipe>::sse_decode(&mut deserializer);
            let api_source = <crate::recipe::FilmRecipe>::sse_decode(&mut deserializer);
            let api_categories = <Vec<
                crate::recipe::edit_document::selective_merge::RecipeCopyCategory,
            >>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(
                    crate::api::ssot_recipe::edit_doc_api::merge_recipes_selective(
                        api_target,
                        api_source,
                        api_categories,
                    ),
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__framing_and_limits__metered_bench_auto_exposure_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "metered_bench_auto_exposure",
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
            let api_exposure_bias_ev = <f32>::sse_decode(&mut deserializer);
            let api_focal_length_mm = <f32>::sse_decode(&mut deserializer);
            let api_limits = <crate::capture::exposure_limits::AutoExposureLimits>::sse_decode(
                &mut deserializer,
            );
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok =
                    Ok::<_, ()>(crate::api::framing_and_limits::metered_bench_auto_exposure(
                        api_scene,
                        api_exposure_bias_ev,
                        api_focal_length_mm,
                        api_limits,
                    ))?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__framing_and_limits__multi_exposure_ev_offset_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "multi_exposure_ev_offset",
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
            let api_frame_count = <u32>::sse_decode(&mut deserializer);
            let api_auto_ev = <bool>::sse_decode(&mut deserializer);
            let api_blend_mode =
                <crate::pipeline::multi_exposure::MultiExposureBlendMode>::sse_decode(
                    &mut deserializer,
                );
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok =
                    Ok::<_, ()>(crate::api::framing_and_limits::multi_exposure_ev_offset(
                        api_frame_count,
                        api_auto_ev,
                        api_blend_mode,
                    ))?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
