use super::*;

pub(crate) fn wire__crate__api__develop_encoded_image_bytes_with_format_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "develop_encoded_image_bytes_with_format",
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
            let api_encoded_bytes = <Vec<u8>>::sse_decode(&mut deserializer);
            let api_recipe = <crate::recipe::FilmRecipe>::sse_decode(&mut deserializer);
            let api_stock_id = <Option<crate::presets::FilmStockId>>::sse_decode(&mut deserializer);
            let api_format = <crate::color_science::photo_encoder::PhotoDeliveryFormat>::sse_decode(
                &mut deserializer,
            );
            let api_quality = <u8>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::develop_encoded_image_bytes_with_format(
                    api_encoded_bytes,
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
pub(crate) fn wire__crate__api__video__develop_log_video_clip_frames_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "develop_log_video_clip_frames",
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
            let api_log_frames_10bit = <Vec<Vec<u16>>>::sse_decode(&mut deserializer);
            let api_width = <u32>::sse_decode(&mut deserializer);
            let api_height = <u32>::sse_decode(&mut deserializer);
            let api_recipe = <crate::recipe::FilmRecipe>::sse_decode(&mut deserializer);
            let api_source = <crate::api::video::HardwareLogSource>::sse_decode(&mut deserializer);
            let api_stock_id = <Option<crate::presets::FilmStockId>>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, crate::capture::error::CaptureError>((move || {
                let output_ok = crate::api::video::develop_log_video_clip_frames(
                    api_log_frames_10bit,
                    api_width,
                    api_height,
                    api_recipe,
                    api_source,
                    api_stock_id,
                )?;
                std::result::Result::Ok(output_ok)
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
            transform_result_sse::<_, crate::capture::error::CaptureError>((move || {
                let output_ok = crate::api::video::develop_log_video_frame(
                    api_log_frame_10bit,
                    api_width,
                    api_height,
                    api_recipe,
                    api_source,
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__develop_rgb_image_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "develop_rgb_image",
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
            let api_width = <u32>::sse_decode(&mut deserializer);
            let api_height = <u32>::sse_decode(&mut deserializer);
            let api_recipe = <crate::recipe::FilmRecipe>::sse_decode(&mut deserializer);
            let api_stock_id = <Option<crate::presets::FilmStockId>>::sse_decode(&mut deserializer);
            let api_jpeg_quality = <u8>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::develop_rgb_image(
                    api_rgb_bytes,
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
pub(crate) fn wire__crate__api__capture__dng_tiff_orientation_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "dng_tiff_orientation",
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
            let api_sensor_orientation_degrees = <u32>::sse_decode(&mut deserializer);
            let api_lens_facing =
                <crate::capture::orientation::LensFacing>::sse_decode(&mut deserializer);
            let api_capture_orientation =
                <crate::capture::orientation::CaptureOrientation>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, crate::capture::error::CaptureError>((move || {
                let output_ok = crate::api::capture::dng_tiff_orientation(
                    api_sensor_orientation_degrees,
                    api_lens_facing,
                    api_capture_orientation,
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__manifest__encode_developed_frame_manifest_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "encode_developed_frame_manifest",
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
            let api_manifest =
                <crate::api::manifest::DevelopedFrameManifest>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, crate::api::manifest::ManifestCodecError>((move || {
                let output_ok =
                    crate::api::manifest::encode_developed_frame_manifest(api_manifest)?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__qr_and_cards__encode_qr_matrix_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "encode_qr_matrix",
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
            let api_payload = <String>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::qr_and_cards::encode_qr_matrix(api_payload)?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__encode_recipe_deep_link_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "encode_recipe_deep_link",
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
                let output_ok = crate::api::encode_recipe_deep_link(api_recipe)?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__encode_recipe_web_share_url_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "encode_recipe_web_share_url",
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
            let api_base_url = <String>::sse_decode(&mut deserializer);
            let api_recipe = <crate::recipe::FilmRecipe>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::encode_recipe_web_share_url(api_base_url, api_recipe)?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__video__encode_rgb8_to_bmp_with_options_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "encode_rgb8_to_bmp_with_options",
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
            let api_width = <u32>::sse_decode(&mut deserializer);
            let api_height = <u32>::sse_decode(&mut deserializer);
            let api_top_down = <bool>::sse_decode(&mut deserializer);
            let api_bits_per_pixel = <u16>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::video::encode_rgb8_to_bmp_with_options(
                    api_rgb_bytes,
                    api_width,
                    api_height,
                    api_top_down,
                    api_bits_per_pixel,
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__video__encode_rgb_to_bmp_bytes_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "encode_rgb_to_bmp_bytes",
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
            let api_width = <u32>::sse_decode(&mut deserializer);
            let api_height = <u32>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(crate::api::video::encode_rgb_to_bmp_bytes(
                    api_rgb_bytes,
                    api_width,
                    api_height,
                ))?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__video__encode_solid_poster_bmp_bytes_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "encode_solid_poster_bmp_bytes",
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
            let api_width = <u32>::sse_decode(&mut deserializer);
            let api_height = <u32>::sse_decode(&mut deserializer);
            let api_r = <u8>::sse_decode(&mut deserializer);
            let api_g = <u8>::sse_decode(&mut deserializer);
            let api_b = <u8>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(crate::api::video::encode_solid_poster_bmp_bytes(
                    api_width, api_height, api_r, api_g, api_b,
                ))?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__grading_tools__estimate_auto_horizon_and_keystone_impl(
    port_: flutter_rust_bridge::for_generated::MessagePort,
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_normal::<flutter_rust_bridge::for_generated::SseCodec, _, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "estimate_auto_horizon_and_keystone",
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
            let api_photo_bytes = <Vec<u8>>::sse_decode(&mut deserializer);
            deserializer.end();
            move |context| {
                transform_result_sse::<_, String>((move || {
                    let output_ok = crate::api::grading_tools::estimate_auto_horizon_and_keystone(
                        api_photo_bytes,
                    )?;
                    std::result::Result::Ok(output_ok)
                })())
            }
        },
    )
}
pub(crate) fn wire__crate__api__capture__evaluate_af_subject_tracking_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "evaluate_af_subject_tracking",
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
                <crate::capture::af_tracking::AfTrackingRequest>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(crate::api::capture::evaluate_af_subject_tracking(
                    api_rgb_bytes,
                    api_request,
                ))?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__capture__evaluate_horizon_level_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "evaluate_horizon_level",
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
                <crate::capture::orientation::HorizonLevelState>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(crate::api::capture::evaluate_horizon_level(
                    api_gravity,
                    api_previous,
                ))?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__video__evaluate_keyframe_easing_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "evaluate_keyframe_easing",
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
            let api_easing =
                <crate::video_pipeline::keyframes::KeyframeEasing>::sse_decode(&mut deserializer);
            let api_t = <f32>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(crate::api::video::evaluate_keyframe_easing(
                    api_easing, api_t,
                ))?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__evaluate_recipe_tone_curves_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "evaluate_recipe_tone_curves",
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
            let api_num_points = <u32>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(crate::api::evaluate_recipe_tone_curves(
                    api_recipe,
                    api_num_points,
                ))?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__capture__export_aces_cct_look_cube_lut_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "export_aces_cct_look_cube_lut",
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
            let api_stock_id = <Option<crate::presets::FilmStockId>>::sse_decode(&mut deserializer);
            let api_title = <String>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::capture::export_aces_cct_look_cube_lut(
                    api_recipe,
                    api_stock_id,
                    api_title,
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__lut_export__export_recipe_lut_bundle_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "export_recipe_lut_bundle",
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
            let api_request =
                <crate::api::lut_export::FrbLutExportRequest>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::lut_export::export_recipe_lut_bundle(api_request)?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__video__export_srgb_recipe_cube_lut_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "export_srgb_recipe_cube_lut",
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
            let api_stock_id = <Option<crate::presets::FilmStockId>>::sse_decode(&mut deserializer);
            let api_dimension = <u32>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(crate::api::video::export_srgb_recipe_cube_lut(
                    api_recipe,
                    api_stock_id,
                    api_dimension,
                ))?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__export_synthetic_raw_dng_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "export_synthetic_raw_dng",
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
            let api_iso = <u32>::sse_decode(&mut deserializer);
            let api_shutter_speed_s = <f32>::sse_decode(&mut deserializer);
            let api_focus_distance_m = <f32>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::export_synthetic_raw_dng(
                    api_scene,
                    api_width,
                    api_height,
                    api_iso,
                    api_shutter_speed_s,
                    api_focus_distance_m,
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__ssot_recipe__edit_doc_api__extract_film_recipe_preset_from_document_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "extract_film_recipe_preset_from_document",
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
            let api_doc = <crate::api::ssot_recipe::edit_doc_api::FrbPhotoEditDocument>::sse_decode(
                &mut deserializer,
            );
            let api_include_point_color = <bool>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(
                    crate::api::ssot_recipe::edit_doc_api::extract_film_recipe_preset_from_document(
                        api_doc,
                        api_include_point_color,
                    ),
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__ssot_recipe__extract_film_sim_recipe_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "extract_film_sim_recipe",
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
                    Ok::<_, ()>(crate::api::ssot_recipe::extract_film_sim_recipe(api_recipe))?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__ssot_recipe__edit_doc_api__extract_filter_stack_from_document_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "extract_filter_stack_from_document",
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
            let api_doc = <crate::api::ssot_recipe::edit_doc_api::FrbPhotoEditDocument>::sse_decode(
                &mut deserializer,
            );
            let api_name = <String>::sse_decode(&mut deserializer);
            let api_description = <String>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(
                    crate::api::ssot_recipe::edit_doc_api::extract_filter_stack_from_document(
                        api_doc,
                        api_name,
                        api_description,
                    ),
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__grading_tools__extract_look_from_reference_photo_impl(
    port_: flutter_rust_bridge::for_generated::MessagePort,
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_normal::<flutter_rust_bridge::for_generated::SseCodec, _, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "extract_look_from_reference_photo",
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
            let api_photo_bytes = <Vec<u8>>::sse_decode(&mut deserializer);
            deserializer.end();
            move |context| {
                transform_result_sse::<_, String>((move || {
                    let output_ok = crate::api::grading_tools::extract_look_from_reference_photo(
                        api_photo_bytes,
                    )?;
                    std::result::Result::Ok(output_ok)
                })())
            }
        },
    )
}
pub(crate) fn wire__crate__api__capture__metadata_edit__extract_photo_user_caption_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "extract_photo_user_caption",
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
                    crate::api::capture::metadata_edit::extract_photo_user_caption(api_photo_bytes),
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__capture__extract_recipe_from_photo_bytes_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "extract_recipe_from_photo_bytes",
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
            let api_jpeg_or_dng_bytes = <Vec<u8>>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, crate::capture::error::CaptureError>((move || {
                let output_ok =
                    crate::api::capture::extract_recipe_from_photo_bytes(&api_jpeg_or_dng_bytes)?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
