use super::*;

pub(crate) fn wire__crate__api__viewfinder__compute_live_scopes_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "compute_live_scopes",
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
            let api_awb_algorithm = <crate::scopes::AwbAlgorithm>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::viewfinder::compute_live_scopes(
                    api_rgb_bytes,
                    api_width,
                    api_height,
                    api_awb_algorithm,
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__viewfinder__compute_rangefinder_patch_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "compute_rangefinder_patch",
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
            let api_rgb = <Vec<u8>>::sse_decode(&mut deserializer);
            let api_width = <u32>::sse_decode(&mut deserializer);
            let api_height = <u32>::sse_decode(&mut deserializer);
            let api_prev_peak_sharpness = <f32>::sse_decode(&mut deserializer);
            let api_prev_sharpness = <f32>::sse_decode(&mut deserializer);
            let api_dial_delta_m = <f32>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(crate::api::viewfinder::compute_rangefinder_patch(
                    api_rgb,
                    api_width,
                    api_height,
                    api_prev_peak_sharpness,
                    api_prev_sharpness,
                    api_dial_delta_m,
                ))?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__viewfinder__compute_scopes_from_encoded_bytes_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "compute_scopes_from_encoded_bytes",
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
            let api_awb_algorithm = <crate::scopes::AwbAlgorithm>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok =
                    Ok::<_, ()>(crate::api::viewfinder::compute_scopes_from_encoded_bytes(
                        api_encoded_bytes,
                        api_awb_algorithm,
                    ))?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__viewfinder__compute_spot_meter_exposure_ev_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "compute_spot_meter_exposure_ev",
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
            let api_norm_x = <f32>::sse_decode(&mut deserializer);
            let api_norm_y = <f32>::sse_decode(&mut deserializer);
            let api_radius_norm = <f32>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok =
                    Ok::<_, ()>(crate::api::viewfinder::compute_spot_meter_exposure_ev(
                        api_rgb_bytes,
                        api_width,
                        api_height,
                        api_norm_x,
                        api_norm_y,
                        api_radius_norm,
                    ))?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__ssot_camera__compute_thin_lens_dof_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "compute_thin_lens_dof",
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
            let api_focal_length_mm = <f64>::sse_decode(&mut deserializer);
            let api_aperture_f_number = <f64>::sse_decode(&mut deserializer);
            let api_focus_distance_m = <f64>::sse_decode(&mut deserializer);
            let api_sensor_width_mm = <f64>::sse_decode(&mut deserializer);
            let api_sensor_height_mm = <f64>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(crate::api::ssot_camera::compute_thin_lens_dof(
                    api_focal_length_mm,
                    api_aperture_f_number,
                    api_focus_distance_m,
                    api_sensor_width_mm,
                    api_sensor_height_mm,
                ))?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__gpu_cache__configure_gpu_cache_dir_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "configure_gpu_cache_dir",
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
            let api_dir = <String>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::gpu_cache::configure_gpu_cache_dir(api_dir)?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__ssot_recipe__edit_doc_api__create_default_modifier_for_kind_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "create_default_modifier_for_kind",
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
            let api_kind = <crate::recipe::edit_document::modifiers::ModifierKind>::sse_decode(
                &mut deserializer,
            );
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(
                    crate::api::ssot_recipe::edit_doc_api::create_default_modifier_for_kind(
                        api_kind,
                    ),
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__ssot_recipe__edit_doc_api__cycle_document_modifier_blend_mode_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "cycle_document_modifier_blend_mode",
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
            let api_id = <u64>::sse_decode(&mut deserializer);
            let api_is_stock_locked = <bool>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok =
                    crate::api::ssot_recipe::edit_doc_api::cycle_document_modifier_blend_mode(
                        api_doc,
                        api_id,
                        api_is_stock_locked,
                    )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__video__decode_bmp_to_10bit_log_frame_packed_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "decode_bmp_to_10bit_log_frame_packed",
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
            let api_bmp_bytes = <Vec<u8>>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(
                    crate::api::video::decode_bmp_to_10bit_log_frame_packed(api_bmp_bytes),
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__video__decode_bmp_to_rgb8_frame_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "decode_bmp_to_rgb8_frame",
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
            let api_bmp_bytes = <Vec<u8>>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::video::decode_bmp_to_rgb8_frame(api_bmp_bytes)?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__manifest__decode_developed_frame_manifest_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "decode_developed_frame_manifest",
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
            let api_json = <String>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, crate::api::manifest::ManifestCodecError>((move || {
                let output_ok = crate::api::manifest::decode_developed_frame_manifest(api_json)?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__decode_recipe_deep_link_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "decode_recipe_deep_link",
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
            let api_url = <String>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::decode_recipe_deep_link(api_url)?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__ssot_recipe__edit_doc_api__decompose_recipe_to_edit_document_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "decompose_recipe_to_edit_document",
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
                let output_ok = Ok::<_, ()>(
                    crate::api::ssot_recipe::edit_doc_api::decompose_recipe_to_edit_document(
                        api_recipe,
                    ),
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__video__default_180_degree_shutter_for_fps_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "default_180_degree_shutter_for_fps",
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
            let api_fps = <u32>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(
                    crate::api::video::default_180_degree_shutter_for_fps(api_fps),
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__capture__default_gps_tagging_mode_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "default_gps_tagging_mode",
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
                let output_ok = Ok::<_, ()>(crate::api::capture::default_gps_tagging_mode())?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__capture__metadata_edit__delete_staged_share_file_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "delete_staged_share_file",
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
            let api_staged_path = <String>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok =
                    crate::api::capture::metadata_edit::delete_staged_share_file(api_staged_path)?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__ssot_recipe__describe_recipe_edit_delta_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "describe_recipe_edit_delta",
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
            let api_previous = <crate::recipe::FilmRecipe>::sse_decode(&mut deserializer);
            let api_next = <crate::recipe::FilmRecipe>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(crate::api::ssot_recipe::describe_recipe_edit_delta(
                    api_previous,
                    api_next,
                ))?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__deserialize_recipe_from_json_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "deserialize_recipe_from_json",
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
            let api_json_str = <String>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::deserialize_recipe_from_json(api_json_str)?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__grading_tools__detect_sensor_dust_spots_impl(
    port_: flutter_rust_bridge::for_generated::MessagePort,
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_normal::<flutter_rust_bridge::for_generated::SseCodec, _, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "detect_sensor_dust_spots",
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
            let api_existing_strokes =
                <Vec<crate::recipe::grading_extensions::SpotHealStroke>>::sse_decode(
                    &mut deserializer,
                );
            let api_max_new_spots = <u32>::sse_decode(&mut deserializer);
            deserializer.end();
            move |context| {
                transform_result_sse::<_, String>((move || {
                    let output_ok = crate::api::grading_tools::detect_sensor_dust_spots(
                        api_photo_bytes,
                        api_existing_strokes,
                        api_max_new_spots,
                    )?;
                    std::result::Result::Ok(output_ok)
                })())
            }
        },
    )
}
pub(crate) fn wire__crate__api__develop_bayer_raw_bytes_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "develop_bayer_raw_bytes",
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
            let api_raw_bytes = <Vec<u8>>::sse_decode(&mut deserializer);
            let api_width = <u32>::sse_decode(&mut deserializer);
            let api_height = <u32>::sse_decode(&mut deserializer);
            let api_recipe = <crate::recipe::FilmRecipe>::sse_decode(&mut deserializer);
            let api_stock_id = <Option<crate::presets::FilmStockId>>::sse_decode(&mut deserializer);
            let api_jpeg_quality = <u8>::sse_decode(&mut deserializer);
            let api_include_dng = <bool>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::develop_bayer_raw_bytes(
                    api_raw_bytes,
                    api_width,
                    api_height,
                    api_recipe,
                    api_stock_id,
                    api_jpeg_quality,
                    api_include_dng,
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__develop_bayer_raw_bytes_with_format_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "develop_bayer_raw_bytes_with_format",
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
            let api_input = <crate::api::BayerRawDevelopInput>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::develop_bayer_raw_bytes_with_format(api_input)?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__capture__develop_capture_file_impl(
    port_: flutter_rust_bridge::for_generated::MessagePort,
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_normal::<flutter_rust_bridge::for_generated::SseCodec, _, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "develop_capture_file",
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
            let api_input_path = <String>::sse_decode(&mut deserializer);
            let api_output_jpeg_path = <String>::sse_decode(&mut deserializer);
            let api_recipe = <crate::recipe::FilmRecipe>::sse_decode(&mut deserializer);
            let api_stock_id = <Option<crate::presets::FilmStockId>>::sse_decode(&mut deserializer);
            let api_finishing =
                <crate::capture::finishing::CaptureFinishing>::sse_decode(&mut deserializer);
            let api_jpeg_quality = <u8>::sse_decode(&mut deserializer);
            deserializer.end();
            move |context| {
                transform_result_sse::<_, crate::capture::error::CaptureError>((move || {
                    let output_ok = crate::api::capture::develop_capture_file(
                        api_input_path,
                        api_output_jpeg_path,
                        api_recipe,
                        api_stock_id,
                        api_finishing,
                        api_jpeg_quality,
                    )?;
                    std::result::Result::Ok(output_ok)
                })())
            }
        },
    )
}
pub(crate) fn wire__crate__api__capture__develop_capture_file_with_delivery_impl(
    port_: flutter_rust_bridge::for_generated::MessagePort,
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_normal::<flutter_rust_bridge::for_generated::SseCodec, _, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "develop_capture_file_with_delivery",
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
            let api_input_path = <String>::sse_decode(&mut deserializer);
            let api_output_photo_path = <String>::sse_decode(&mut deserializer);
            let api_recipe = <crate::recipe::FilmRecipe>::sse_decode(&mut deserializer);
            let api_stock_id = <Option<crate::presets::FilmStockId>>::sse_decode(&mut deserializer);
            let api_finishing =
                <crate::capture::finishing::CaptureFinishing>::sse_decode(&mut deserializer);
            let api_delivery =
                <crate::api::capture::CaptureDeliveryOptions>::sse_decode(&mut deserializer);
            deserializer.end();
            move |context| {
                transform_result_sse::<_, crate::capture::error::CaptureError>((move || {
                    let output_ok = crate::api::capture::develop_capture_file_with_delivery(
                        api_input_path,
                        api_output_photo_path,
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
pub(crate) fn wire__crate__api__develop_dng_bytes_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "develop_dng_bytes",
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
            let api_recipe = <crate::recipe::FilmRecipe>::sse_decode(&mut deserializer);
            let api_stock_id = <Option<crate::presets::FilmStockId>>::sse_decode(&mut deserializer);
            let api_jpeg_quality = <u8>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::develop_dng_bytes(
                    api_dng_bytes,
                    api_recipe,
                    api_stock_id,
                    api_jpeg_quality,
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__develop_dng_bytes_with_format_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "develop_dng_bytes_with_format",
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
            let api_recipe = <crate::recipe::FilmRecipe>::sse_decode(&mut deserializer);
            let api_stock_id = <Option<crate::presets::FilmStockId>>::sse_decode(&mut deserializer);
            let api_format = <crate::color_science::photo_encoder::PhotoDeliveryFormat>::sse_decode(
                &mut deserializer,
            );
            let api_quality = <u8>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::develop_dng_bytes_with_format(
                    api_dng_bytes,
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
pub(crate) fn wire__crate__api__develop_encoded_image_bytes_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "develop_encoded_image_bytes",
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
            let api_jpeg_quality = <u8>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::develop_encoded_image_bytes(
                    api_encoded_bytes,
                    api_recipe,
                    api_stock_id,
                    api_jpeg_quality,
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
