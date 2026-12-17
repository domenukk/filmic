use super::*;

// Section: dart2rust

impl SseDecode for String {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <Vec<u8>>::sse_decode(deserializer);
        return String::from_utf8(inner).unwrap();
    }
}

impl SseDecode for crate::api::viewfinder::AfSubjectLockRequest {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_width = <u32>::sse_decode(deserializer);
        let mut var_height = <u32>::sse_decode(deserializer);
        let mut var_mode = <crate::capture::af_tracking::AfTrackingMode>::sse_decode(deserializer);
        let mut var_centerXNorm = <f32>::sse_decode(deserializer);
        let mut var_centerYNorm = <f32>::sse_decode(deserializer);
        let mut var_widthNorm = <f32>::sse_decode(deserializer);
        let mut var_heightNorm = <f32>::sse_decode(deserializer);
        return crate::api::viewfinder::AfSubjectLockRequest {
            width: var_width,
            height: var_height,
            mode: var_mode,
            center_x_norm: var_centerXNorm,
            center_y_norm: var_centerYNorm,
            width_norm: var_widthNorm,
            height_norm: var_heightNorm,
        };
    }
}

impl SseDecode for crate::capture::af_tracking::AfTrackingMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::capture::af_tracking::AfTrackingMode::Off,
            1 => crate::capture::af_tracking::AfTrackingMode::FacePriority,
            2 => crate::capture::af_tracking::AfTrackingMode::ObjectTracking,
            3 => crate::capture::af_tracking::AfTrackingMode::FaceAndObject,
            _ => unreachable!("Invalid variant for AfTrackingMode: {}", inner),
        };
    }
}

impl SseDecode for crate::capture::af_tracking::AfTrackingRequest {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_mode = <crate::capture::af_tracking::AfTrackingMode>::sse_decode(deserializer);
        let mut var_width = <u32>::sse_decode(deserializer);
        let mut var_height = <u32>::sse_decode(deserializer);
        let mut var_hardwareFaces =
            <Vec<crate::capture::af_tracking::HardwareFaceRect>>::sse_decode(deserializer);
        let mut var_hasAnchorPoint = <bool>::sse_decode(deserializer);
        let mut var_anchorXNorm = <f32>::sse_decode(deserializer);
        let mut var_anchorYNorm = <f32>::sse_decode(deserializer);
        let mut var_hasPreviousTrack = <bool>::sse_decode(deserializer);
        let mut var_prevCenterXNorm = <f32>::sse_decode(deserializer);
        let mut var_prevCenterYNorm = <f32>::sse_decode(deserializer);
        let mut var_prevWidthNorm = <f32>::sse_decode(deserializer);
        let mut var_prevHeightNorm = <f32>::sse_decode(deserializer);
        return crate::capture::af_tracking::AfTrackingRequest {
            mode: var_mode,
            width: var_width,
            height: var_height,
            hardware_faces: var_hardwareFaces,
            has_anchor_point: var_hasAnchorPoint,
            anchor_x_norm: var_anchorXNorm,
            anchor_y_norm: var_anchorYNorm,
            has_previous_track: var_hasPreviousTrack,
            prev_center_x_norm: var_prevCenterXNorm,
            prev_center_y_norm: var_prevCenterYNorm,
            prev_width_norm: var_prevWidthNorm,
            prev_height_norm: var_prevHeightNorm,
        };
    }
}

impl SseDecode for crate::capture::af_tracking::AfTrackingUpdate {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_mode = <crate::capture::af_tracking::AfTrackingMode>::sse_decode(deserializer);
        let mut var_subjectKind =
            <crate::capture::af_tracking::TrackedSubjectKind>::sse_decode(deserializer);
        let mut var_trackingLocked = <bool>::sse_decode(deserializer);
        let mut var_centerXNorm = <f32>::sse_decode(deserializer);
        let mut var_centerYNorm = <f32>::sse_decode(deserializer);
        let mut var_widthNorm = <f32>::sse_decode(deserializer);
        let mut var_heightNorm = <f32>::sse_decode(deserializer);
        let mut var_confidence = <f32>::sse_decode(deserializer);
        let mut var_estimatedDistanceM = <f32>::sse_decode(deserializer);
        return crate::capture::af_tracking::AfTrackingUpdate {
            mode: var_mode,
            subject_kind: var_subjectKind,
            tracking_locked: var_trackingLocked,
            center_x_norm: var_centerXNorm,
            center_y_norm: var_centerYNorm,
            width_norm: var_widthNorm,
            height_norm: var_heightNorm,
            confidence: var_confidence,
            estimated_distance_m: var_estimatedDistanceM,
        };
    }
}

impl SseDecode for crate::optics::types::AnamorphicCoating {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::optics::types::AnamorphicCoating::CookeBlue,
            1 => crate::optics::types::AnamorphicCoating::VintageAmber,
            2 => crate::optics::types::AnamorphicCoating::MagentaSciFi,
            3 => crate::optics::types::AnamorphicCoating::NeutralWhite,
            _ => unreachable!("Invalid variant for AnamorphicCoating: {}", inner),
        };
    }
}

impl SseDecode for crate::optics::types::AnamorphicDesqueeze {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::optics::types::AnamorphicDesqueeze::Spherical1_0x,
            1 => crate::optics::types::AnamorphicDesqueeze::Desqueeze1_25x,
            2 => crate::optics::types::AnamorphicDesqueeze::Desqueeze1_33x,
            3 => crate::optics::types::AnamorphicDesqueeze::Desqueeze1_50x,
            4 => crate::optics::types::AnamorphicDesqueeze::Desqueeze1_60x,
            5 => crate::optics::types::AnamorphicDesqueeze::Desqueeze1_80x,
            6 => crate::optics::types::AnamorphicDesqueeze::Desqueeze2_00x,
            _ => unreachable!("Invalid variant for AnamorphicDesqueeze: {}", inner),
        };
    }
}

impl SseDecode for crate::optics::types::ApertureBladeCount {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::optics::types::ApertureBladeCount::Circular,
            1 => crate::optics::types::ApertureBladeCount::Five,
            2 => crate::optics::types::ApertureBladeCount::Six,
            3 => crate::optics::types::ApertureBladeCount::Seven,
            4 => crate::optics::types::ApertureBladeCount::Eight,
            5 => crate::optics::types::ApertureBladeCount::Nine,
            _ => unreachable!("Invalid variant for ApertureBladeCount: {}", inner),
        };
    }
}

impl SseDecode for crate::pipeline::dng::archival::ArchivalDngOutcome {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::pipeline::dng::archival::ArchivalDngOutcome::Compressed,
            1 => crate::pipeline::dng::archival::ArchivalDngOutcome::AlreadyCompressed,
            2 => crate::pipeline::dng::archival::ArchivalDngOutcome::NotApplicable,
            _ => unreachable!("Invalid variant for ArchivalDngOutcome: {}", inner),
        };
    }
}

impl SseDecode for crate::pipeline::dng::archival::ArchivalDngReport {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_outcome =
            <crate::pipeline::dng::archival::ArchivalDngOutcome>::sse_decode(deserializer);
        let mut var_originalBytes = <u64>::sse_decode(deserializer);
        let mut var_archivedBytes = <u64>::sse_decode(deserializer);
        return crate::pipeline::dng::archival::ArchivalDngReport {
            outcome: var_outcome,
            original_bytes: var_originalBytes,
            archived_bytes: var_archivedBytes,
        };
    }
}

impl SseDecode for crate::capture::finishing::AspectFrame {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::capture::finishing::AspectFrame::Native,
            1 => crate::capture::finishing::AspectFrame::Ratio3x2,
            2 => crate::capture::finishing::AspectFrame::Ratio4x3,
            3 => crate::capture::finishing::AspectFrame::Ratio1x1,
            4 => crate::capture::finishing::AspectFrame::Ratio16x9,
            5 => crate::capture::finishing::AspectFrame::Ratio65x24,
            6 => crate::capture::finishing::AspectFrame::Ratio2_39x1,
            7 => crate::capture::finishing::AspectFrame::Ratio1_85x1,
            8 => crate::capture::finishing::AspectFrame::Ratio4x5,
            9 => crate::capture::finishing::AspectFrame::Ratio2_35x1,
            10 => crate::capture::finishing::AspectFrame::Ratio2_76x1,
            11 => crate::capture::finishing::AspectFrame::Ratio1_66x1,
            12 => crate::capture::finishing::AspectFrame::Ratio1_375x1,
            _ => unreachable!("Invalid variant for AspectFrame: {}", inner),
        };
    }
}

impl SseDecode for crate::capture::exposure_limits::AutoExposureLimits {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_minIso = <u32>::sse_decode(deserializer);
        let mut var_maxIso = <u32>::sse_decode(deserializer);
        let mut var_minShutterSpeedS = <f64>::sse_decode(deserializer);
        let mut var_maxShutterSpeedS = <f64>::sse_decode(deserializer);
        let mut var_reciprocalFocalMinShutter = <bool>::sse_decode(deserializer);
        return crate::capture::exposure_limits::AutoExposureLimits {
            min_iso: var_minIso,
            max_iso: var_maxIso,
            min_shutter_speed_s: var_minShutterSpeedS,
            max_shutter_speed_s: var_maxShutterSpeedS,
            reciprocal_focal_min_shutter: var_reciprocalFocalMinShutter,
        };
    }
}

impl SseDecode for crate::capture::exposure_limits::AutoExposureReadoutInput {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_rawIso = <u32>::sse_decode(deserializer);
        let mut var_rawShutterS = <f64>::sse_decode(deserializer);
        let mut var_prevDisplayIso = <u32>::sse_decode(deserializer);
        let mut var_prevDisplayShutterS = <f64>::sse_decode(deserializer);
        let mut var_elapsedSinceIsoChangeMs = <u32>::sse_decode(deserializer);
        let mut var_elapsedSinceShutterChangeMs = <u32>::sse_decode(deserializer);
        let mut var_limits =
            <crate::capture::exposure_limits::AutoExposureLimits>::sse_decode(deserializer);
        let mut var_focalLengthMm = <f32>::sse_decode(deserializer);
        return crate::capture::exposure_limits::AutoExposureReadoutInput {
            raw_iso: var_rawIso,
            raw_shutter_s: var_rawShutterS,
            prev_display_iso: var_prevDisplayIso,
            prev_display_shutter_s: var_prevDisplayShutterS,
            elapsed_since_iso_change_ms: var_elapsedSinceIsoChangeMs,
            elapsed_since_shutter_change_ms: var_elapsedSinceShutterChangeMs,
            limits: var_limits,
            focal_length_mm: var_focalLengthMm,
        };
    }
}

impl SseDecode for crate::color_science::auto_geometry_and_dust::AutoGeometrySuggestion {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_horizonRollDeg = <f32>::sse_decode(deserializer);
        let mut var_keystonePitch = <f32>::sse_decode(deserializer);
        let mut var_confidence = <f32>::sse_decode(deserializer);
        return crate::color_science::auto_geometry_and_dust::AutoGeometrySuggestion {
            horizon_roll_deg: var_horizonRollDeg,
            keystone_pitch: var_keystonePitch,
            confidence: var_confidence,
        };
    }
}

impl SseDecode for crate::recipe::edit_document::auto_solve::AutoSolveKind {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::recipe::edit_document::auto_solve::AutoSolveKind::WhiteBalance,
            1 => crate::recipe::edit_document::auto_solve::AutoSolveKind::Tone,
            2 => crate::recipe::edit_document::auto_solve::AutoSolveKind::Denoise,
            3 => crate::recipe::edit_document::auto_solve::AutoSolveKind::Level,
            4 => crate::recipe::edit_document::auto_solve::AutoSolveKind::Dust,
            5 => crate::recipe::edit_document::auto_solve::AutoSolveKind::NegativeDmin,
            _ => unreachable!("Invalid variant for AutoSolveKind: {}", inner),
        };
    }
}

impl SseDecode for crate::recipe::edit_document::auto_solve::AutoSolveResult {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_kind =
            <crate::recipe::edit_document::auto_solve::AutoSolveKind>::sse_decode(deserializer);
        let mut var_temperatureK = <f32>::sse_decode(deserializer);
        let mut var_tint = <f32>::sse_decode(deserializer);
        let mut var_exposureCompensation = <f32>::sse_decode(deserializer);
        let mut var_highlightRolloff = <f32>::sse_decode(deserializer);
        let mut var_shadowLift = <f32>::sse_decode(deserializer);
        let mut var_denoiseLuma = <f32>::sse_decode(deserializer);
        let mut var_denoiseChroma = <f32>::sse_decode(deserializer);
        let mut var_horizonRollDeg = <f32>::sse_decode(deserializer);
        let mut var_keystonePitch = <f32>::sse_decode(deserializer);
        let mut var_addedDustSpots = <u32>::sse_decode(deserializer);
        let mut var_negativeScanConfig = <Option<
            crate::color_science::darkroom_chemistry::neg_scan::NegativeScanConfig,
        >>::sse_decode(deserializer);
        let mut var_confidence = <f32>::sse_decode(deserializer);
        let mut var_sampledFrameCount = <u32>::sse_decode(deserializer);
        let mut var_summary = <String>::sse_decode(deserializer);
        return crate::recipe::edit_document::auto_solve::AutoSolveResult {
            kind: var_kind,
            temperature_k: var_temperatureK,
            tint: var_tint,
            exposure_compensation: var_exposureCompensation,
            highlight_rolloff: var_highlightRolloff,
            shadow_lift: var_shadowLift,
            denoise_luma: var_denoiseLuma,
            denoise_chroma: var_denoiseChroma,
            horizon_roll_deg: var_horizonRollDeg,
            keystone_pitch: var_keystonePitch,
            added_dust_spots: var_addedDustSpots,
            negative_scan_config: var_negativeScanConfig,
            confidence: var_confidence,
            sampled_frame_count: var_sampledFrameCount,
            summary: var_summary,
        };
    }
}

impl SseDecode for crate::scopes::AwbAlgorithm {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::scopes::AwbAlgorithm::GrayWorld,
            1 => crate::scopes::AwbAlgorithm::WeightedGrayWorld,
            2 => crate::scopes::AwbAlgorithm::WhitePatch,
            _ => unreachable!("Invalid variant for AwbAlgorithm: {}", inner),
        };
    }
}

impl SseDecode for crate::scopes::AwbTelemetry {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_rGain = <f32>::sse_decode(deserializer);
        let mut var_gGain = <f32>::sse_decode(deserializer);
        let mut var_bGain = <f32>::sse_decode(deserializer);
        let mut var_estimatedTemperatureK = <f32>::sse_decode(deserializer);
        let mut var_estimatedTint = <f32>::sse_decode(deserializer);
        return crate::scopes::AwbTelemetry {
            r_gain: var_rGain,
            g_gain: var_gGain,
            b_gain: var_bGain,
            estimated_temperature_k: var_estimatedTemperatureK,
            estimated_tint: var_estimatedTint,
        };
    }
}

impl SseDecode for crate::api::BayerRawDevelopInput {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_rawBytes = <Vec<u8>>::sse_decode(deserializer);
        let mut var_width = <u32>::sse_decode(deserializer);
        let mut var_height = <u32>::sse_decode(deserializer);
        let mut var_recipe = <crate::recipe::FilmRecipe>::sse_decode(deserializer);
        let mut var_stockId = <Option<crate::presets::FilmStockId>>::sse_decode(deserializer);
        let mut var_format =
            <crate::color_science::photo_encoder::PhotoDeliveryFormat>::sse_decode(deserializer);
        let mut var_quality = <u8>::sse_decode(deserializer);
        let mut var_includeDng = <bool>::sse_decode(deserializer);
        return crate::api::BayerRawDevelopInput {
            raw_bytes: var_rawBytes,
            width: var_width,
            height: var_height,
            recipe: var_recipe,
            stock_id: var_stockId,
            format: var_format,
            quality: var_quality,
            include_dng: var_includeDng,
        };
    }
}

impl SseDecode for crate::color_science::bleach_bypass::BleachBypassMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::color_science::bleach_bypass::BleachBypassMode::None,
            1 => crate::color_science::bleach_bypass::BleachBypassMode::Subtle25,
            2 => crate::color_science::bleach_bypass::BleachBypassMode::Moderate50,
            3 => crate::color_science::bleach_bypass::BleachBypassMode::Full100,
            _ => unreachable!("Invalid variant for BleachBypassMode: {}", inner),
        };
    }
}

impl SseDecode for bool {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        deserializer.cursor.read_u8().unwrap() != 0
    }
}

impl SseDecode for crate::capture::exposure_limits::BoundedExposureResult {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_shutterSpeedS = <f64>::sse_decode(deserializer);
        let mut var_exposureTimeNs = <u64>::sse_decode(deserializer);
        let mut var_iso = <u32>::sse_decode(deserializer);
        let mut var_clampedIso = <bool>::sse_decode(deserializer);
        let mut var_clampedShutter = <bool>::sse_decode(deserializer);
        let mut var_residualEvOffset = <f32>::sse_decode(deserializer);
        return crate::capture::exposure_limits::BoundedExposureResult {
            shutter_speed_s: var_shutterSpeedS,
            exposure_time_ns: var_exposureTimeNs,
            iso: var_iso,
            clamped_iso: var_clampedIso,
            clamped_shutter: var_clampedShutter,
            residual_ev_offset: var_residualEvOffset,
        };
    }
}

impl SseDecode for crate::api::ssot_camera::CameraLensRoutingCandidate {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_cameraId = <String>::sse_decode(deserializer);
        let mut var_equivalentFocalMm = <f64>::sse_decode(deserializer);
        let mut var_effectiveMegapixels = <f64>::sse_decode(deserializer);
        let mut var_minFocusDistanceDiopters = <Option<f64>>::sse_decode(deserializer);
        return crate::api::ssot_camera::CameraLensRoutingCandidate {
            camera_id: var_cameraId,
            equivalent_focal_mm: var_equivalentFocalMm,
            effective_megapixels: var_effectiveMegapixels,
            min_focus_distance_diopters: var_minFocusDistanceDiopters,
        };
    }
}

impl SseDecode for crate::api::capture::CaptureDeliveryOptions {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_format =
            <crate::color_science::photo_encoder::PhotoDeliveryFormat>::sse_decode(deserializer);
        let mut var_quality = <u8>::sse_decode(deserializer);
        let mut var_captureTimestamp = <Option<
            crate::capture::exif_xmp::timestamp::CaptureTimestamp,
        >>::sse_decode(deserializer);
        return crate::api::capture::CaptureDeliveryOptions {
            format: var_format,
            quality: var_quality,
            capture_timestamp: var_captureTimestamp,
        };
    }
}

impl SseDecode for crate::capture::error::CaptureError {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_kind = <crate::capture::error::CaptureErrorKind>::sse_decode(deserializer);
        let mut var_detail = <String>::sse_decode(deserializer);
        return crate::capture::error::CaptureError {
            kind: var_kind,
            detail: var_detail,
        };
    }
}

impl SseDecode for crate::capture::error::CaptureErrorKind {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::capture::error::CaptureErrorKind::InvalidInput,
            1 => crate::capture::error::CaptureErrorKind::Io,
            2 => crate::capture::error::CaptureErrorKind::Decode,
            3 => crate::capture::error::CaptureErrorKind::UnsupportedFormat,
            4 => crate::capture::error::CaptureErrorKind::UnsupportedCfa,
            5 => crate::capture::error::CaptureErrorKind::DimensionMismatch,
            6 => crate::capture::error::CaptureErrorKind::CfaMismatch,
            7 => crate::capture::error::CaptureErrorKind::Develop,
            8 => crate::capture::error::CaptureErrorKind::Encode,
            _ => unreachable!("Invalid variant for CaptureErrorKind: {}", inner),
        };
    }
}

impl SseDecode for crate::capture::finishing::CaptureFinishing {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_framing = <crate::capture::finishing::FramingSpec>::sse_decode(deserializer);
        let mut var_orientation =
            <crate::capture::transform::TiffOrientation>::sse_decode(deserializer);
        let mut var_output =
            <crate::capture::finishing::OutputResolution>::sse_decode(deserializer);
        let mut var_gps = <Option<crate::capture::gps::GpsCoordinates>>::sse_decode(deserializer);
        let mut var_previewExposureMatch =
            <Option<crate::capture::finishing::PreviewExposureMatch>>::sse_decode(deserializer);
        return crate::capture::finishing::CaptureFinishing {
            framing: var_framing,
            orientation: var_orientation,
            output: var_output,
            gps: var_gps,
            preview_exposure_match: var_previewExposureMatch,
        };
    }
}

impl SseDecode for crate::capture::orientation::CaptureOrientation {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::capture::orientation::CaptureOrientation::Deg0,
            1 => crate::capture::orientation::CaptureOrientation::Deg90,
            2 => crate::capture::orientation::CaptureOrientation::Deg180,
            3 => crate::capture::orientation::CaptureOrientation::Deg270,
            _ => unreachable!("Invalid variant for CaptureOrientation: {}", inner),
        };
    }
}

impl SseDecode for crate::api::capture::CaptureTier {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::api::capture::CaptureTier::Raw,
            1 => crate::api::capture::CaptureTier::HardwareJpeg,
            _ => unreachable!("Invalid variant for CaptureTier: {}", inner),
        };
    }
}

impl SseDecode for crate::capture::exif_xmp::timestamp::CaptureTimestamp {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_unixEpochMs = <i64>::sse_decode(deserializer);
        let mut var_utcOffsetMinutes = <i16>::sse_decode(deserializer);
        return crate::capture::exif_xmp::timestamp::CaptureTimestamp {
            unix_epoch_ms: var_unixEpochMs,
            utc_offset_minutes: var_utcOffsetMinutes,
        };
    }
}

impl SseDecode for crate::recipe::color_curves::ChannelIsolationMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::recipe::color_curves::ChannelIsolationMode::Off,
            1 => crate::recipe::color_curves::ChannelIsolationMode::Red,
            2 => crate::recipe::color_curves::ChannelIsolationMode::Green,
            3 => crate::recipe::color_curves::ChannelIsolationMode::Blue,
            4 => crate::recipe::color_curves::ChannelIsolationMode::Luminance,
            _ => unreachable!("Invalid variant for ChannelIsolationMode: {}", inner),
        };
    }
}

impl SseDecode for crate::api::ssot_camera::CloseFocusHandoffRequest {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_isRearCamera = <bool>::sse_decode(deserializer);
        let mut var_sourceCameraId = <String>::sse_decode(deserializer);
        let mut var_defaultMainCameraId = <Option<String>>::sse_decode(deserializer);
        let mut var_framedFocalMmOverride = <Option<f64>>::sse_decode(deserializer);
        let mut var_candidates =
            <Vec<crate::api::ssot_camera::CameraLensRoutingCandidate>>::sse_decode(deserializer);
        let mut var_focusDistanceM = <Option<f64>>::sse_decode(deserializer);
        let mut var_sensorDiopters = <Option<f64>>::sse_decode(deserializer);
        return crate::api::ssot_camera::CloseFocusHandoffRequest {
            is_rear_camera: var_isRearCamera,
            source_camera_id: var_sourceCameraId,
            default_main_camera_id: var_defaultMainCameraId,
            framed_focal_mm_override: var_framedFocalMmOverride,
            candidates: var_candidates,
            focus_distance_m: var_focusDistanceM,
            sensor_diopters: var_sensorDiopters,
        };
    }
}

impl SseDecode for crate::api::ssot_camera::CloseFocusHandoffResult {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_targetCameraId = <String>::sse_decode(deserializer);
        let mut var_targetEquivalentFocalMm = <f64>::sse_decode(deserializer);
        let mut var_cropFactor = <f64>::sse_decode(deserializer);
        let mut var_exitDistanceM = <f64>::sse_decode(deserializer);
        let mut var_isTeleCloseFocus = <bool>::sse_decode(deserializer);
        let mut var_minTriggerDiopters = <Option<f64>>::sse_decode(deserializer);
        let mut var_shouldEnter = <bool>::sse_decode(deserializer);
        let mut var_shouldExit = <bool>::sse_decode(deserializer);
        return crate::api::ssot_camera::CloseFocusHandoffResult {
            target_camera_id: var_targetCameraId,
            target_equivalent_focal_mm: var_targetEquivalentFocalMm,
            crop_factor: var_cropFactor,
            exit_distance_m: var_exitDistanceM,
            is_tele_close_focus: var_isTeleCloseFocus,
            min_trigger_diopters: var_minTriggerDiopters,
            should_enter: var_shouldEnter,
            should_exit: var_shouldExit,
        };
    }
}

impl SseDecode for crate::recipe::grading_extensions::ColorBalanceThreeWay {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_shadowLuma = <f32>::sse_decode(deserializer);
        let mut var_midtoneHueDeg = <f32>::sse_decode(deserializer);
        let mut var_midtoneSaturation = <f32>::sse_decode(deserializer);
        let mut var_midtoneLuma = <f32>::sse_decode(deserializer);
        let mut var_highlightLuma = <f32>::sse_decode(deserializer);
        return crate::recipe::grading_extensions::ColorBalanceThreeWay {
            shadow_luma: var_shadowLuma,
            midtone_hue_deg: var_midtoneHueDeg,
            midtone_saturation: var_midtoneSaturation,
            midtone_luma: var_midtoneLuma,
            highlight_luma: var_highlightLuma,
        };
    }
}

impl SseDecode for crate::recipe::color_curves::ColorCurvesConfig {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_masterLuma =
            <Option<crate::recipe::color_curves::FreeformSplineCurve>>::sse_decode(deserializer);
        let mut var_red =
            <Option<crate::recipe::color_curves::FreeformSplineCurve>>::sse_decode(deserializer);
        let mut var_green =
            <Option<crate::recipe::color_curves::FreeformSplineCurve>>::sse_decode(deserializer);
        let mut var_blue =
            <Option<crate::recipe::color_curves::FreeformSplineCurve>>::sse_decode(deserializer);
        let mut var_chromaByLuma = <Option<[f32; 8]>>::sse_decode(deserializer);
        let mut var_chromaByChroma = <Option<[f32; 8]>>::sse_decode(deserializer);
        let mut var_guidedOklabChromaSmooth = <f32>::sse_decode(deserializer);
        return crate::recipe::color_curves::ColorCurvesConfig {
            master_luma: var_masterLuma,
            red: var_red,
            green: var_green,
            blue: var_blue,
            chroma_by_luma: var_chromaByLuma,
            chroma_by_chroma: var_chromaByChroma,
            guided_oklab_chroma_smooth: var_guidedOklabChromaSmooth,
        };
    }
}

impl SseDecode for crate::api::capture::CompositeFramesRequest {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_frames = <Vec<Vec<u8>>>::sse_decode(deserializer);
        let mut var_blendMode =
            <crate::pipeline::multi_exposure::MultiExposureBlendMode>::sse_decode(deserializer);
        let mut var_autoEv = <bool>::sse_decode(deserializer);
        let mut var_recipe = <crate::recipe::FilmRecipe>::sse_decode(deserializer);
        let mut var_stockId = <Option<crate::presets::FilmStockId>>::sse_decode(deserializer);
        let mut var_format =
            <crate::color_science::photo_encoder::PhotoDeliveryFormat>::sse_decode(deserializer);
        let mut var_quality = <u8>::sse_decode(deserializer);
        return crate::api::capture::CompositeFramesRequest {
            frames: var_frames,
            blend_mode: var_blendMode,
            auto_ev: var_autoEv,
            recipe: var_recipe,
            stock_id: var_stockId,
            format: var_format,
            quality: var_quality,
        };
    }
}

impl SseDecode for crate::color_science::cross_processing::CrossProcessMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::color_science::cross_processing::CrossProcessMode::None,
            1 => crate::color_science::cross_processing::CrossProcessMode::E6InC41,
            2 => crate::color_science::cross_processing::CrossProcessMode::C41InE6,
            3 => crate::color_science::cross_processing::CrossProcessMode::ColorChrome,
            4 => crate::color_science::cross_processing::CrossProcessMode::ColorChromeBlue,
            5 => crate::color_science::cross_processing::CrossProcessMode::LumaSkinPro,
            _ => unreachable!("Invalid variant for CrossProcessMode: {}", inner),
        };
    }
}

impl SseDecode for crate::color_science::lut_3d::CustomLutSummary {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_title = <String>::sse_decode(deserializer);
        let mut var_dimension = <u32>::sse_decode(deserializer);
        let mut var_latticePoints = <u32>::sse_decode(deserializer);
        let mut var_domainMin = <Vec<f32>>::sse_decode(deserializer);
        let mut var_domainMax = <Vec<f32>>::sse_decode(deserializer);
        return crate::color_science::lut_3d::CustomLutSummary {
            title: var_title,
            dimension: var_dimension,
            lattice_points: var_latticePoints,
            domain_min: var_domainMin,
            domain_max: var_domainMax,
        };
    }
}

impl SseDecode for crate::color_science::toning::DarkroomToner {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::color_science::toning::DarkroomToner::None,
            1 => crate::color_science::toning::DarkroomToner::Selenium,
            2 => crate::color_science::toning::DarkroomToner::Sepia,
            3 => crate::color_science::toning::DarkroomToner::Cyanotype,
            4 => crate::color_science::toning::DarkroomToner::PlatinumPalladium,
            5 => crate::color_science::toning::DarkroomToner::GoldChloride,
            _ => unreachable!("Invalid variant for DarkroomToner: {}", inner),
        };
    }
}

impl SseDecode for crate::api::video::DecodedRgbBmpFrame {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_rgbBytes = <Vec<u8>>::sse_decode(deserializer);
        let mut var_width = <u32>::sse_decode(deserializer);
        let mut var_height = <u32>::sse_decode(deserializer);
        return crate::api::video::DecodedRgbBmpFrame {
            rgb_bytes: var_rgbBytes,
            width: var_width,
            height: var_height,
        };
    }
}

impl SseDecode for crate::recipe::optics_and_emulsion::DehazeMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::recipe::optics_and_emulsion::DehazeMode::LocalContrast,
            1 => crate::recipe::optics_and_emulsion::DehazeMode::DarkChannelGuided,
            _ => unreachable!("Invalid variant for DehazeMode: {}", inner),
        };
    }
}

impl SseDecode for crate::api::capture::DeliveredCaptureFile {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_developed =
            <crate::api::capture::DevelopedCaptureFile>::sse_decode(deserializer);
        let mut var_deliveryFormat =
            <crate::color_science::photo_encoder::PhotoDeliveryFormat>::sse_decode(deserializer);
        let mut var_captureTimestamp = <Option<
            crate::capture::exif_xmp::timestamp::CaptureTimestamp,
        >>::sse_decode(deserializer);
        let mut var_sourceDngArchival =
            <Option<crate::pipeline::dng::archival::ArchivalDngReport>>::sse_decode(deserializer);
        return crate::api::capture::DeliveredCaptureFile {
            developed: var_developed,
            delivery_format: var_deliveryFormat,
            capture_timestamp: var_captureTimestamp,
            source_dng_archival: var_sourceDngArchival,
        };
    }
}

impl SseDecode for crate::capture::focus_zone::DepthOfFieldZone {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_nearLimitM = <f32>::sse_decode(deserializer);
        let mut var_farLimitM = <f32>::sse_decode(deserializer);
        let mut var_hyperfocalDistanceM = <f32>::sse_decode(deserializer);
        return crate::capture::focus_zone::DepthOfFieldZone {
            near_limit_m: var_nearLimitM,
            far_limit_m: var_farLimitM,
            hyperfocal_distance_m: var_hyperfocalDistanceM,
        };
    }
}

impl SseDecode for crate::api::capture::DevelopedCaptureFile {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_outputJpegPath = <String>::sse_decode(deserializer);
        let mut var_outputDngPath = <Option<String>>::sse_decode(deserializer);
        let mut var_previewJpegBytes = <Vec<u8>>::sse_decode(deserializer);
        let mut var_ungradedPreviewJpegBytes = <Vec<u8>>::sse_decode(deserializer);
        let mut var_tier = <crate::api::capture::CaptureTier>::sse_decode(deserializer);
        let mut var_plan = <crate::capture::finishing::FinishingPlan>::sse_decode(deserializer);
        let mut var_manifest =
            <crate::api::manifest::DevelopedFrameManifest>::sse_decode(deserializer);
        let mut var_exposureMatchEv = <f32>::sse_decode(deserializer);
        let mut var_contrastMatchDelta = <f32>::sse_decode(deserializer);
        return crate::api::capture::DevelopedCaptureFile {
            output_jpeg_path: var_outputJpegPath,
            output_dng_path: var_outputDngPath,
            preview_jpeg_bytes: var_previewJpegBytes,
            ungraded_preview_jpeg_bytes: var_ungradedPreviewJpegBytes,
            tier: var_tier,
            plan: var_plan,
            manifest: var_manifest,
            exposure_match_ev: var_exposureMatchEv,
            contrast_match_delta: var_contrastMatchDelta,
        };
    }
}

impl SseDecode for crate::api::manifest::DevelopedFrameManifest {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_formatVersion = <u32>::sse_decode(deserializer);
        let mut var_width = <u32>::sse_decode(deserializer);
        let mut var_height = <u32>::sse_decode(deserializer);
        let mut var_executionBackend = <String>::sse_decode(deserializer);
        let mut var_processingTimeMs = <f32>::sse_decode(deserializer);
        let mut var_scopes = <crate::scopes::FrameScopes>::sse_decode(deserializer);
        let mut var_rawMetadata = <Option<crate::api::RawMetadataInfo>>::sse_decode(deserializer);
        let mut var_gps = <Option<crate::capture::gps::GpsCoordinates>>::sse_decode(deserializer);
        let mut var_stackId = <Option<String>>::sse_decode(deserializer);
        let mut var_rawOwnerId = <Option<String>>::sse_decode(deserializer);
        let mut var_renderOrdinal = <u32>::sse_decode(deserializer);
        let mut var_isRawOnly = <bool>::sse_decode(deserializer);
        return crate::api::manifest::DevelopedFrameManifest {
            format_version: var_formatVersion,
            width: var_width,
            height: var_height,
            execution_backend: var_executionBackend,
            processing_time_ms: var_processingTimeMs,
            scopes: var_scopes,
            raw_metadata: var_rawMetadata,
            gps: var_gps,
            stack_id: var_stackId,
            raw_owner_id: var_rawOwnerId,
            render_ordinal: var_renderOrdinal,
            is_raw_only: var_isRawOnly,
        };
    }
}

impl SseDecode for crate::api::DevelopedPhotoResult {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_width = <u32>::sse_decode(deserializer);
        let mut var_height = <u32>::sse_decode(deserializer);
        let mut var_jpegBytes = <Vec<u8>>::sse_decode(deserializer);
        let mut var_previewBmpBytes = <Vec<u8>>::sse_decode(deserializer);
        let mut var_ungradedBmpBytes = <Vec<u8>>::sse_decode(deserializer);
        let mut var_dngBytes = <Option<Vec<u8>>>::sse_decode(deserializer);
        let mut var_scopes = <crate::scopes::FrameScopes>::sse_decode(deserializer);
        let mut var_executionBackend = <String>::sse_decode(deserializer);
        let mut var_processingTimeMs = <f32>::sse_decode(deserializer);
        return crate::api::DevelopedPhotoResult {
            width: var_width,
            height: var_height,
            jpeg_bytes: var_jpegBytes,
            preview_bmp_bytes: var_previewBmpBytes,
            ungraded_bmp_bytes: var_ungradedBmpBytes,
            dng_bytes: var_dngBytes,
            scopes: var_scopes,
            execution_backend: var_executionBackend,
            processing_time_ms: var_processingTimeMs,
        };
    }
}

impl SseDecode for crate::color_science::darkroom_chemistry::DirCouplerMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::color_science::darkroom_chemistry::DirCouplerMode::EdgeOnly,
1 => crate::color_science::darkroom_chemistry::DirCouplerMode::FullDensityNeutralPreserving,
2 => crate::color_science::darkroom_chemistry::DirCouplerMode::AsymmetricHighExposure,
3 => crate::color_science::darkroom_chemistry::DirCouplerMode::PositiveSlideComplement,
            _ => unreachable!("Invalid variant for DirCouplerMode: {}", inner),
        };
    }
}

impl SseDecode for crate::api::dng_preview_session::DngPreviewSessionInfo {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_sessionId = <u64>::sse_decode(deserializer);
        let mut var_width = <u32>::sse_decode(deserializer);
        let mut var_height = <u32>::sse_decode(deserializer);
        let mut var_orientationDegrees = <u32>::sse_decode(deserializer);
        return crate::api::dng_preview_session::DngPreviewSessionInfo {
            session_id: var_sessionId,
            width: var_width,
            height: var_height,
            orientation_degrees: var_orientationDegrees,
        };
    }
}

impl SseDecode for crate::capture::header_inspect::EncodedImageHeaderInfo {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_ext = <String>::sse_decode(deserializer);
        let mut var_originalSuffix = <String>::sse_decode(deserializer);
        let mut var_mimeType = <String>::sse_decode(deserializer);
        let mut var_width = <u32>::sse_decode(deserializer);
        let mut var_height = <u32>::sse_decode(deserializer);
        let mut var_isJpeg = <bool>::sse_decode(deserializer);
        return crate::capture::header_inspect::EncodedImageHeaderInfo {
            ext: var_ext,
            original_suffix: var_originalSuffix,
            mime_type: var_mimeType,
            width: var_width,
            height: var_height,
            is_jpeg: var_isJpeg,
        };
    }
}

impl SseDecode for crate::api::EngineStatusInfo {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_engineVersion = <String>::sse_decode(deserializer);
        let mut var_activeBackend = <String>::sse_decode(deserializer);
        let mut var_gpuAccelerated = <bool>::sse_decode(deserializer);
        let mut var_compiledKernelCount = <u32>::sse_decode(deserializer);
        let mut var_filmStockCount = <u32>::sse_decode(deserializer);
        let mut var_embeddedLutCount = <u32>::sse_decode(deserializer);
        return crate::api::EngineStatusInfo {
            engine_version: var_engineVersion,
            active_backend: var_activeBackend,
            gpu_accelerated: var_gpuAccelerated,
            compiled_kernel_count: var_compiledKernelCount,
            film_stock_count: var_filmStockCount,
            embedded_lut_count: var_embeddedLutCount,
        };
    }
}

impl SseDecode for crate::capture::exposure_limits::ExposureControlMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::capture::exposure_limits::ExposureControlMode::Auto,
            1 => crate::capture::exposure_limits::ExposureControlMode::ShutterPriority,
            2 => crate::capture::exposure_limits::ExposureControlMode::IsoPriority,
            3 => crate::capture::exposure_limits::ExposureControlMode::Manual,
            _ => unreachable!("Invalid variant for ExposureControlMode: {}", inner),
        };
    }
}

impl SseDecode for crate::color_science::look_extract::ExtractedPhotoLook {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_recipe = <crate::recipe::FilmRecipe>::sse_decode(deserializer);
        let mut var_cubeLutText = <String>::sse_decode(deserializer);
        let mut var_shadowSwatchHex = <String>::sse_decode(deserializer);
        let mut var_midtoneSwatchHex = <String>::sse_decode(deserializer);
        let mut var_highlightSwatchHex = <String>::sse_decode(deserializer);
        let mut var_paletteHexes = <Vec<String>>::sse_decode(deserializer);
        let mut var_summary = <String>::sse_decode(deserializer);
        let mut var_estimatedContrast = <f32>::sse_decode(deserializer);
        let mut var_estimatedSaturation = <f32>::sse_decode(deserializer);
        let mut var_estimatedGrain = <f32>::sse_decode(deserializer);
        return crate::color_science::look_extract::ExtractedPhotoLook {
            recipe: var_recipe,
            cube_lut_text: var_cubeLutText,
            shadow_swatch_hex: var_shadowSwatchHex,
            midtone_swatch_hex: var_midtoneSwatchHex,
            highlight_swatch_hex: var_highlightSwatchHex,
            palette_hexes: var_paletteHexes,
            summary: var_summary,
            estimated_contrast: var_estimatedContrast,
            estimated_saturation: var_estimatedSaturation,
            estimated_grain: var_estimatedGrain,
        };
    }
}

impl SseDecode for f32 {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        deserializer.cursor.read_f32::<NativeEndian>().unwrap()
    }
}

impl SseDecode for [f32; 3] {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <Vec<f32>>::sse_decode(deserializer);
        return flutter_rust_bridge::for_generated::from_vec_to_array(inner);
    }
}

impl SseDecode for [f32; 4] {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <Vec<f32>>::sse_decode(deserializer);
        return flutter_rust_bridge::for_generated::from_vec_to_array(inner);
    }
}
