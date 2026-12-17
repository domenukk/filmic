use super::*;

pub(crate) fn wire__crate__api__framing_and_limits__resolve_exposure_priority_limits_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "resolve_exposure_priority_limits",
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
            let api_mode = <crate::capture::exposure_limits::ExposureControlMode>::sse_decode(
                &mut deserializer,
            );
            let api_locked_shutter_s = <f64>::sse_decode(&mut deserializer);
            let api_locked_iso = <u32>::sse_decode(&mut deserializer);
            let api_guardrails = <crate::capture::exposure_limits::AutoExposureLimits>::sse_decode(
                &mut deserializer,
            );
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(
                    crate::api::framing_and_limits::resolve_exposure_priority_limits(
                        api_mode,
                        api_locked_shutter_s,
                        api_locked_iso,
                        api_guardrails,
                    ),
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__ssot_recipe__resolve_interactive_lod_preview_dims_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "resolve_interactive_lod_preview_dims",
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
            let api_full_width = <u32>::sse_decode(&mut deserializer);
            let api_full_height = <u32>::sse_decode(&mut deserializer);
            let api_mode =
                <crate::api::ssot_recipe::FrbInteractiveLodMode>::sse_decode(&mut deserializer);
            let api_target_max_edge = <u32>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(
                    crate::api::ssot_recipe::resolve_interactive_lod_preview_dims(
                        api_full_width,
                        api_full_height,
                        api_mode,
                        api_target_max_edge,
                    ),
                )?;
                std::result::Result::Ok(output_ok)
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
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__ssot_recipe__edit_doc_api__run_photo_auto_solve_impl(
    port_: flutter_rust_bridge::for_generated::MessagePort,
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_normal::<flutter_rust_bridge::for_generated::SseCodec, _, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "run_photo_auto_solve",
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
            let api_kind = <crate::recipe::edit_document::auto_solve::AutoSolveKind>::sse_decode(
                &mut deserializer,
            );
            let api_doc = <crate::api::ssot_recipe::edit_doc_api::FrbPhotoEditDocument>::sse_decode(
                &mut deserializer,
            );
            let api_photo_bytes = <Vec<u8>>::sse_decode(&mut deserializer);
            let api_iso = <u32>::sse_decode(&mut deserializer);
            let api_optional_dng_bytes = <Option<Vec<u8>>>::sse_decode(&mut deserializer);
            deserializer.end();
            move |context| {
                transform_result_sse::<_, String>((move || {
                    let output_ok = crate::api::ssot_recipe::edit_doc_api::run_photo_auto_solve(
                        api_kind,
                        api_doc,
                        api_photo_bytes,
                        api_iso,
                        api_optional_dng_bytes,
                    )?;
                    std::result::Result::Ok(output_ok)
                })())
            }
        },
    )
}
pub(crate) fn wire__crate__api__ssot_recipe__edit_doc_api__run_video_clip_auto_solve_impl(
    port_: flutter_rust_bridge::for_generated::MessagePort,
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_normal::<flutter_rust_bridge::for_generated::SseCodec, _, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "run_video_clip_auto_solve",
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
            let api_kind = <crate::recipe::edit_document::auto_solve::AutoSolveKind>::sse_decode(
                &mut deserializer,
            );
            let api_doc = <crate::api::ssot_recipe::edit_doc_api::FrbPhotoEditDocument>::sse_decode(
                &mut deserializer,
            );
            let api_encoded_frames = <Vec<Vec<u8>>>::sse_decode(&mut deserializer);
            let api_iso = <u32>::sse_decode(&mut deserializer);
            deserializer.end();
            move |context| {
                transform_result_sse::<_, String>((move || {
                    let output_ok =
                        crate::api::ssot_recipe::edit_doc_api::run_video_clip_auto_solve(
                            api_kind,
                            api_doc,
                            api_encoded_frames,
                            api_iso,
                        )?;
                    std::result::Result::Ok(output_ok)
                })())
            }
        },
    )
}
pub(crate) fn wire__crate__api__ssot_recipe__sample_freeform_spline_curve_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "sample_freeform_spline_curve",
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
            let api_points = <Vec<crate::recipe::color_curves::SplineControlPoint>>::sse_decode(
                &mut deserializer,
            );
            let api_sample_count = <u32>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok =
                    Ok::<_, ()>(crate::api::ssot_recipe::sample_freeform_spline_curve(
                        api_points,
                        api_sample_count,
                    ))?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__grading_tools__sample_photo_color_and_wb_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "sample_photo_color_and_wb",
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
            let api_norm_x = <f32>::sse_decode(&mut deserializer);
            let api_norm_y = <f32>::sse_decode(&mut deserializer);
            let api_sample_radius_norm = <f32>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::grading_tools::sample_photo_color_and_wb(
                    api_photo_bytes,
                    api_norm_x,
                    api_norm_y,
                    api_sample_radius_norm,
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__viewfinder__sample_synthetic_scene_depth_m_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "sample_synthetic_scene_depth_m",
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
            let api_u_norm = <f32>::sse_decode(&mut deserializer);
            let api_v_norm = <f32>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok =
                    Ok::<_, ()>(crate::api::viewfinder::sample_synthetic_scene_depth_m(
                        api_scene, api_u_norm, api_v_norm,
                    ))?;
                std::result::Result::Ok(output_ok)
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
                let output_ok = Ok::<_, ()>(crate::api::sanitize_recipe(api_recipe))?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__ssot_recipe__edit_doc_api__saved_filter_stack_to_json_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "saved_filter_stack_to_json",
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
            let api_stack =
                <crate::api::ssot_recipe::edit_doc_api::FrbSavedFilterStackDocument>::sse_decode(
                    &mut deserializer,
                );
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok =
                    crate::api::ssot_recipe::edit_doc_api::saved_filter_stack_to_json(api_stack)?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__qr_and_cards__scan_qr_from_encoded_image_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "scan_qr_from_encoded_image",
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
            let api_image_bytes = <Vec<u8>>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, crate::capture::error::CaptureError>((move || {
                let output_ok =
                    crate::api::qr_and_cards::scan_qr_from_encoded_image(api_image_bytes)?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__qr_and_cards__scan_qr_from_rgb8_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "scan_qr_from_rgb8",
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
                let output_ok = Ok::<_, ()>(crate::api::qr_and_cards::scan_qr_from_rgb8(
                    api_rgb_bytes,
                    api_width,
                    api_height,
                ))?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__capture__metadata_edit__scrub_dng_metadata_for_share_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "scrub_dng_metadata_for_share",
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
                let output_ok = crate::api::capture::metadata_edit::scrub_dng_metadata_for_share(
                    api_dng_bytes,
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__capture__metadata_edit__scrub_video_location_file_for_share_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "scrub_video_location_file_for_share",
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
            let api_input_path = <String>::sse_decode(&mut deserializer);
            let api_output_path = <String>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok =
                    crate::api::capture::metadata_edit::scrub_video_location_file_for_share(
                        api_input_path,
                        api_output_path,
                    )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__capture__metadata_edit__scrub_video_location_for_share_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "scrub_video_location_for_share",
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
            let api_video_bytes = <Vec<u8>>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::capture::metadata_edit::scrub_video_location_for_share(
                    api_video_bytes,
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__capture__metadata_edit__scrub_video_metadata_for_share_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "scrub_video_metadata_for_share",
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
            let api_video_bytes = <Vec<u8>>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok = crate::api::capture::metadata_edit::scrub_video_metadata_for_share(
                    api_video_bytes,
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__select_best_windows_camera_format_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "select_best_windows_camera_format",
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
            let api_options =
                <Vec<crate::api::FrbWindowsCameraFormat>>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok =
                    Ok::<_, ()>(crate::api::select_best_windows_camera_format(api_options))?;
                std::result::Result::Ok(output_ok)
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
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__framing_and_limits__set_active_edit_crop_factor_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "set_active_edit_crop_factor",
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
            let api_crop_factor = <f32>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(
                    crate::api::framing_and_limits::set_active_edit_crop_factor(api_crop_factor),
                )?;
                std::result::Result::Ok(output_ok)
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
                let output_ok = Ok::<_, ()>(crate::api::set_active_engine_recipe(api_recipe))?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__ssot_recipe__edit_doc_api__set_document_modifier_strength_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "set_document_modifier_strength",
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
            let api_strength = <f32>::sse_decode(&mut deserializer);
            let api_is_stock_locked = <bool>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, String>((move || {
                let output_ok =
                    crate::api::ssot_recipe::edit_doc_api::set_document_modifier_strength(
                        api_doc,
                        api_id,
                        api_strength,
                        api_is_stock_locked,
                    )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__framing_and_limits__solve_bounded_auto_exposure_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "solve_bounded_auto_exposure",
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
            let api_metered = <crate::capture::exposure_limits::MeteredExposureInput>::sse_decode(
                &mut deserializer,
            );
            let api_sensor =
                <crate::capture::exposure_limits::SensorExposureCapabilities>::sse_decode(
                    &mut deserializer,
                );
            let api_limits = <crate::capture::exposure_limits::AutoExposureLimits>::sse_decode(
                &mut deserializer,
            );
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok =
                    Ok::<_, ()>(crate::api::framing_and_limits::solve_bounded_auto_exposure(
                        api_metered,
                        api_sensor,
                        api_limits,
                    ))?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__grading_tools__solve_two_point_horizon_roll_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "solve_two_point_horizon_roll",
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
            let api_start_x = <f32>::sse_decode(&mut deserializer);
            let api_start_y = <f32>::sse_decode(&mut deserializer);
            let api_end_x = <f32>::sse_decode(&mut deserializer);
            let api_end_y = <f32>::sse_decode(&mut deserializer);
            let api_aspect_ratio = <f32>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok =
                    Ok::<_, ()>(crate::api::grading_tools::solve_two_point_horizon_roll(
                        api_start_x,
                        api_start_y,
                        api_end_x,
                        api_end_y,
                        api_aspect_ratio,
                    ))?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__ssot_camera__solve_web_bounded_auto_exposure_step_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "solve_web_bounded_auto_exposure_step",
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
            let api_input =
                <crate::api::ssot_camera::WebAutoExposureInput>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(
                    crate::api::ssot_camera::solve_web_bounded_auto_exposure_step(api_input),
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__framing_and_limits__stabilize_auto_exposure_readout_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "stabilize_auto_exposure_readout",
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
            let api_input = <crate::capture::exposure_limits::AutoExposureReadoutInput>::sse_decode(
                &mut deserializer,
            );
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(
                    crate::api::framing_and_limits::stabilize_auto_exposure_readout(api_input),
                )?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
pub(crate) fn wire__crate__api__capture__metadata_edit__stage_scrubbed_video_file_for_share_impl(
    port_: flutter_rust_bridge::for_generated::MessagePort,
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_normal::<flutter_rust_bridge::for_generated::SseCodec, _, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "stage_scrubbed_video_file_for_share",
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
            let api_source_path = <String>::sse_decode(&mut deserializer);
            let api_display_file_name = <String>::sse_decode(&mut deserializer);
            deserializer.end();
            move |context| {
                transform_result_sse::<_, String>((move || {
                    let output_ok =
                        crate::api::capture::metadata_edit::stage_scrubbed_video_file_for_share(
                            api_source_path,
                            api_display_file_name,
                        )?;
                    std::result::Result::Ok(output_ok)
                })())
            }
        },
    )
}
pub(crate) fn wire__crate__api__ssot_camera__step_imu_orientation_filter_impl(
    ptr_: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len_: i32,
    data_len_: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    FLUTTER_RUST_BRIDGE_HANDLER.wrap_sync::<flutter_rust_bridge::for_generated::SseCodec, _>(
        flutter_rust_bridge::for_generated::TaskInfo {
            debug_name: "step_imu_orientation_filter",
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
            let api_prev =
                <crate::api::ssot_camera::ImuOrientationState>::sse_decode(&mut deserializer);
            let api_sample =
                <crate::api::ssot_camera::ImuSampleInput>::sse_decode(&mut deserializer);
            deserializer.end();
            transform_result_sse::<_, ()>((move || {
                let output_ok = Ok::<_, ()>(crate::api::ssot_camera::step_imu_orientation_filter(
                    api_prev, api_sample,
                ))?;
                std::result::Result::Ok(output_ok)
            })())
        },
    )
}
