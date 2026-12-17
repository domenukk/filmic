use super::*;

impl SseEncode for crate::recipe::edit_document::auto_solve::AutoSolveResult {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <crate::recipe::edit_document::auto_solve::AutoSolveKind>::sse_encode(
            self.kind, serializer,
        );
        <f32>::sse_encode(self.temperature_k, serializer);
        <f32>::sse_encode(self.tint, serializer);
        <f32>::sse_encode(self.exposure_compensation, serializer);
        <f32>::sse_encode(self.highlight_rolloff, serializer);
        <f32>::sse_encode(self.shadow_lift, serializer);
        <f32>::sse_encode(self.denoise_luma, serializer);
        <f32>::sse_encode(self.denoise_chroma, serializer);
        <f32>::sse_encode(self.horizon_roll_deg, serializer);
        <f32>::sse_encode(self.keystone_pitch, serializer);
        <u32>::sse_encode(self.added_dust_spots, serializer);
        <Option<crate::color_science::darkroom_chemistry::neg_scan::NegativeScanConfig>>::sse_encode(self.negative_scan_config, serializer);
        <f32>::sse_encode(self.confidence, serializer);
        <u32>::sse_encode(self.sampled_frame_count, serializer);
        <String>::sse_encode(self.summary, serializer);
    }
}

impl SseEncode for crate::scopes::AwbAlgorithm {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::scopes::AwbAlgorithm::GrayWorld => 0,
                crate::scopes::AwbAlgorithm::WeightedGrayWorld => 1,
                crate::scopes::AwbAlgorithm::WhitePatch => 2,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::scopes::AwbTelemetry {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f32>::sse_encode(self.r_gain, serializer);
        <f32>::sse_encode(self.g_gain, serializer);
        <f32>::sse_encode(self.b_gain, serializer);
        <f32>::sse_encode(self.estimated_temperature_k, serializer);
        <f32>::sse_encode(self.estimated_tint, serializer);
    }
}

impl SseEncode for crate::api::BayerRawDevelopInput {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <Vec<u8>>::sse_encode(self.raw_bytes, serializer);
        <u32>::sse_encode(self.width, serializer);
        <u32>::sse_encode(self.height, serializer);
        <crate::recipe::FilmRecipe>::sse_encode(self.recipe, serializer);
        <Option<crate::presets::FilmStockId>>::sse_encode(self.stock_id, serializer);
        <crate::color_science::photo_encoder::PhotoDeliveryFormat>::sse_encode(
            self.format,
            serializer,
        );
        <u8>::sse_encode(self.quality, serializer);
        <bool>::sse_encode(self.include_dng, serializer);
    }
}

impl SseEncode for crate::color_science::bleach_bypass::BleachBypassMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::color_science::bleach_bypass::BleachBypassMode::None => 0,
                crate::color_science::bleach_bypass::BleachBypassMode::Subtle25 => 1,
                crate::color_science::bleach_bypass::BleachBypassMode::Moderate50 => 2,
                crate::color_science::bleach_bypass::BleachBypassMode::Full100 => 3,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for bool {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        serializer.cursor.write_u8(self as _).unwrap();
    }
}

impl SseEncode for crate::capture::exposure_limits::BoundedExposureResult {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f64>::sse_encode(self.shutter_speed_s, serializer);
        <u64>::sse_encode(self.exposure_time_ns, serializer);
        <u32>::sse_encode(self.iso, serializer);
        <bool>::sse_encode(self.clamped_iso, serializer);
        <bool>::sse_encode(self.clamped_shutter, serializer);
        <f32>::sse_encode(self.residual_ev_offset, serializer);
    }
}

impl SseEncode for crate::api::ssot_camera::CameraLensRoutingCandidate {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <String>::sse_encode(self.camera_id, serializer);
        <f64>::sse_encode(self.equivalent_focal_mm, serializer);
        <f64>::sse_encode(self.effective_megapixels, serializer);
        <Option<f64>>::sse_encode(self.min_focus_distance_diopters, serializer);
    }
}

impl SseEncode for crate::api::capture::CaptureDeliveryOptions {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <crate::color_science::photo_encoder::PhotoDeliveryFormat>::sse_encode(
            self.format,
            serializer,
        );
        <u8>::sse_encode(self.quality, serializer);
        <Option<crate::capture::exif_xmp::timestamp::CaptureTimestamp>>::sse_encode(
            self.capture_timestamp,
            serializer,
        );
    }
}

impl SseEncode for crate::capture::error::CaptureError {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <crate::capture::error::CaptureErrorKind>::sse_encode(self.kind, serializer);
        <String>::sse_encode(self.detail, serializer);
    }
}

impl SseEncode for crate::capture::error::CaptureErrorKind {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::capture::error::CaptureErrorKind::InvalidInput => 0,
                crate::capture::error::CaptureErrorKind::Io => 1,
                crate::capture::error::CaptureErrorKind::Decode => 2,
                crate::capture::error::CaptureErrorKind::UnsupportedFormat => 3,
                crate::capture::error::CaptureErrorKind::UnsupportedCfa => 4,
                crate::capture::error::CaptureErrorKind::DimensionMismatch => 5,
                crate::capture::error::CaptureErrorKind::CfaMismatch => 6,
                crate::capture::error::CaptureErrorKind::Develop => 7,
                crate::capture::error::CaptureErrorKind::Encode => 8,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::capture::finishing::CaptureFinishing {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <crate::capture::finishing::FramingSpec>::sse_encode(self.framing, serializer);
        <crate::capture::transform::TiffOrientation>::sse_encode(self.orientation, serializer);
        <crate::capture::finishing::OutputResolution>::sse_encode(self.output, serializer);
        <Option<crate::capture::gps::GpsCoordinates>>::sse_encode(self.gps, serializer);
        <Option<crate::capture::finishing::PreviewExposureMatch>>::sse_encode(
            self.preview_exposure_match,
            serializer,
        );
    }
}

impl SseEncode for crate::capture::orientation::CaptureOrientation {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::capture::orientation::CaptureOrientation::Deg0 => 0,
                crate::capture::orientation::CaptureOrientation::Deg90 => 1,
                crate::capture::orientation::CaptureOrientation::Deg180 => 2,
                crate::capture::orientation::CaptureOrientation::Deg270 => 3,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::api::capture::CaptureTier {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::api::capture::CaptureTier::Raw => 0,
                crate::api::capture::CaptureTier::HardwareJpeg => 1,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::capture::exif_xmp::timestamp::CaptureTimestamp {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i64>::sse_encode(self.unix_epoch_ms, serializer);
        <i16>::sse_encode(self.utc_offset_minutes, serializer);
    }
}

impl SseEncode for crate::recipe::color_curves::ChannelIsolationMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::recipe::color_curves::ChannelIsolationMode::Off => 0,
                crate::recipe::color_curves::ChannelIsolationMode::Red => 1,
                crate::recipe::color_curves::ChannelIsolationMode::Green => 2,
                crate::recipe::color_curves::ChannelIsolationMode::Blue => 3,
                crate::recipe::color_curves::ChannelIsolationMode::Luminance => 4,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::api::ssot_camera::CloseFocusHandoffRequest {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_rear_camera, serializer);
        <String>::sse_encode(self.source_camera_id, serializer);
        <Option<String>>::sse_encode(self.default_main_camera_id, serializer);
        <Option<f64>>::sse_encode(self.framed_focal_mm_override, serializer);
        <Vec<crate::api::ssot_camera::CameraLensRoutingCandidate>>::sse_encode(
            self.candidates,
            serializer,
        );
        <Option<f64>>::sse_encode(self.focus_distance_m, serializer);
        <Option<f64>>::sse_encode(self.sensor_diopters, serializer);
    }
}

impl SseEncode for crate::api::ssot_camera::CloseFocusHandoffResult {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <String>::sse_encode(self.target_camera_id, serializer);
        <f64>::sse_encode(self.target_equivalent_focal_mm, serializer);
        <f64>::sse_encode(self.crop_factor, serializer);
        <f64>::sse_encode(self.exit_distance_m, serializer);
        <bool>::sse_encode(self.is_tele_close_focus, serializer);
        <Option<f64>>::sse_encode(self.min_trigger_diopters, serializer);
        <bool>::sse_encode(self.should_enter, serializer);
        <bool>::sse_encode(self.should_exit, serializer);
    }
}

impl SseEncode for crate::recipe::grading_extensions::ColorBalanceThreeWay {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f32>::sse_encode(self.shadow_luma, serializer);
        <f32>::sse_encode(self.midtone_hue_deg, serializer);
        <f32>::sse_encode(self.midtone_saturation, serializer);
        <f32>::sse_encode(self.midtone_luma, serializer);
        <f32>::sse_encode(self.highlight_luma, serializer);
    }
}

impl SseEncode for crate::recipe::color_curves::ColorCurvesConfig {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <Option<crate::recipe::color_curves::FreeformSplineCurve>>::sse_encode(
            self.master_luma,
            serializer,
        );
        <Option<crate::recipe::color_curves::FreeformSplineCurve>>::sse_encode(
            self.red, serializer,
        );
        <Option<crate::recipe::color_curves::FreeformSplineCurve>>::sse_encode(
            self.green, serializer,
        );
        <Option<crate::recipe::color_curves::FreeformSplineCurve>>::sse_encode(
            self.blue, serializer,
        );
        <Option<[f32; 8]>>::sse_encode(self.chroma_by_luma, serializer);
        <Option<[f32; 8]>>::sse_encode(self.chroma_by_chroma, serializer);
        <f32>::sse_encode(self.guided_oklab_chroma_smooth, serializer);
    }
}

impl SseEncode for crate::api::capture::CompositeFramesRequest {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <Vec<Vec<u8>>>::sse_encode(self.frames, serializer);
        <crate::pipeline::multi_exposure::MultiExposureBlendMode>::sse_encode(
            self.blend_mode,
            serializer,
        );
        <bool>::sse_encode(self.auto_ev, serializer);
        <crate::recipe::FilmRecipe>::sse_encode(self.recipe, serializer);
        <Option<crate::presets::FilmStockId>>::sse_encode(self.stock_id, serializer);
        <crate::color_science::photo_encoder::PhotoDeliveryFormat>::sse_encode(
            self.format,
            serializer,
        );
        <u8>::sse_encode(self.quality, serializer);
    }
}

impl SseEncode for crate::color_science::cross_processing::CrossProcessMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::color_science::cross_processing::CrossProcessMode::None => 0,
                crate::color_science::cross_processing::CrossProcessMode::E6InC41 => 1,
                crate::color_science::cross_processing::CrossProcessMode::C41InE6 => 2,
                crate::color_science::cross_processing::CrossProcessMode::ColorChrome => 3,
                crate::color_science::cross_processing::CrossProcessMode::ColorChromeBlue => 4,
                crate::color_science::cross_processing::CrossProcessMode::LumaSkinPro => 5,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::color_science::lut_3d::CustomLutSummary {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <String>::sse_encode(self.title, serializer);
        <u32>::sse_encode(self.dimension, serializer);
        <u32>::sse_encode(self.lattice_points, serializer);
        <Vec<f32>>::sse_encode(self.domain_min, serializer);
        <Vec<f32>>::sse_encode(self.domain_max, serializer);
    }
}

impl SseEncode for crate::color_science::toning::DarkroomToner {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::color_science::toning::DarkroomToner::None => 0,
                crate::color_science::toning::DarkroomToner::Selenium => 1,
                crate::color_science::toning::DarkroomToner::Sepia => 2,
                crate::color_science::toning::DarkroomToner::Cyanotype => 3,
                crate::color_science::toning::DarkroomToner::PlatinumPalladium => 4,
                crate::color_science::toning::DarkroomToner::GoldChloride => 5,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::api::video::DecodedRgbBmpFrame {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <Vec<u8>>::sse_encode(self.rgb_bytes, serializer);
        <u32>::sse_encode(self.width, serializer);
        <u32>::sse_encode(self.height, serializer);
    }
}

impl SseEncode for crate::recipe::optics_and_emulsion::DehazeMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::recipe::optics_and_emulsion::DehazeMode::LocalContrast => 0,
                crate::recipe::optics_and_emulsion::DehazeMode::DarkChannelGuided => 1,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::api::capture::DeliveredCaptureFile {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <crate::api::capture::DevelopedCaptureFile>::sse_encode(self.developed, serializer);
        <crate::color_science::photo_encoder::PhotoDeliveryFormat>::sse_encode(
            self.delivery_format,
            serializer,
        );
        <Option<crate::capture::exif_xmp::timestamp::CaptureTimestamp>>::sse_encode(
            self.capture_timestamp,
            serializer,
        );
        <Option<crate::pipeline::dng::archival::ArchivalDngReport>>::sse_encode(
            self.source_dng_archival,
            serializer,
        );
    }
}

impl SseEncode for crate::capture::focus_zone::DepthOfFieldZone {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f32>::sse_encode(self.near_limit_m, serializer);
        <f32>::sse_encode(self.far_limit_m, serializer);
        <f32>::sse_encode(self.hyperfocal_distance_m, serializer);
    }
}

impl SseEncode for crate::api::capture::DevelopedCaptureFile {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <String>::sse_encode(self.output_jpeg_path, serializer);
        <Option<String>>::sse_encode(self.output_dng_path, serializer);
        <Vec<u8>>::sse_encode(self.preview_jpeg_bytes, serializer);
        <Vec<u8>>::sse_encode(self.ungraded_preview_jpeg_bytes, serializer);
        <crate::api::capture::CaptureTier>::sse_encode(self.tier, serializer);
        <crate::capture::finishing::FinishingPlan>::sse_encode(self.plan, serializer);
        <crate::api::manifest::DevelopedFrameManifest>::sse_encode(self.manifest, serializer);
        <f32>::sse_encode(self.exposure_match_ev, serializer);
        <f32>::sse_encode(self.contrast_match_delta, serializer);
    }
}

impl SseEncode for crate::api::manifest::DevelopedFrameManifest {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <u32>::sse_encode(self.format_version, serializer);
        <u32>::sse_encode(self.width, serializer);
        <u32>::sse_encode(self.height, serializer);
        <String>::sse_encode(self.execution_backend, serializer);
        <f32>::sse_encode(self.processing_time_ms, serializer);
        <crate::scopes::FrameScopes>::sse_encode(self.scopes, serializer);
        <Option<crate::api::RawMetadataInfo>>::sse_encode(self.raw_metadata, serializer);
        <Option<crate::capture::gps::GpsCoordinates>>::sse_encode(self.gps, serializer);
        <Option<String>>::sse_encode(self.stack_id, serializer);
        <Option<String>>::sse_encode(self.raw_owner_id, serializer);
        <u32>::sse_encode(self.render_ordinal, serializer);
        <bool>::sse_encode(self.is_raw_only, serializer);
    }
}

impl SseEncode for crate::api::DevelopedPhotoResult {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <u32>::sse_encode(self.width, serializer);
        <u32>::sse_encode(self.height, serializer);
        <Vec<u8>>::sse_encode(self.jpeg_bytes, serializer);
        <Vec<u8>>::sse_encode(self.preview_bmp_bytes, serializer);
        <Vec<u8>>::sse_encode(self.ungraded_bmp_bytes, serializer);
        <Option<Vec<u8>>>::sse_encode(self.dng_bytes, serializer);
        <crate::scopes::FrameScopes>::sse_encode(self.scopes, serializer);
        <String>::sse_encode(self.execution_backend, serializer);
        <f32>::sse_encode(self.processing_time_ms, serializer);
    }
}

impl SseEncode for crate::color_science::darkroom_chemistry::DirCouplerMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(match self {crate::color_science::darkroom_chemistry::DirCouplerMode::EdgeOnly => { 0 }
crate::color_science::darkroom_chemistry::DirCouplerMode::FullDensityNeutralPreserving => { 1 }
crate::color_science::darkroom_chemistry::DirCouplerMode::AsymmetricHighExposure => { 2 }
crate::color_science::darkroom_chemistry::DirCouplerMode::PositiveSlideComplement => { 3 }
 _ => { unimplemented!(""); }}, serializer);
    }
}

impl SseEncode for crate::api::dng_preview_session::DngPreviewSessionInfo {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <u64>::sse_encode(self.session_id, serializer);
        <u32>::sse_encode(self.width, serializer);
        <u32>::sse_encode(self.height, serializer);
        <u32>::sse_encode(self.orientation_degrees, serializer);
    }
}

impl SseEncode for crate::capture::header_inspect::EncodedImageHeaderInfo {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <String>::sse_encode(self.ext, serializer);
        <String>::sse_encode(self.original_suffix, serializer);
        <String>::sse_encode(self.mime_type, serializer);
        <u32>::sse_encode(self.width, serializer);
        <u32>::sse_encode(self.height, serializer);
        <bool>::sse_encode(self.is_jpeg, serializer);
    }
}

impl SseEncode for crate::api::EngineStatusInfo {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <String>::sse_encode(self.engine_version, serializer);
        <String>::sse_encode(self.active_backend, serializer);
        <bool>::sse_encode(self.gpu_accelerated, serializer);
        <u32>::sse_encode(self.compiled_kernel_count, serializer);
        <u32>::sse_encode(self.film_stock_count, serializer);
        <u32>::sse_encode(self.embedded_lut_count, serializer);
    }
}

impl SseEncode for crate::capture::exposure_limits::ExposureControlMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::capture::exposure_limits::ExposureControlMode::Auto => 0,
                crate::capture::exposure_limits::ExposureControlMode::ShutterPriority => 1,
                crate::capture::exposure_limits::ExposureControlMode::IsoPriority => 2,
                crate::capture::exposure_limits::ExposureControlMode::Manual => 3,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::color_science::look_extract::ExtractedPhotoLook {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <crate::recipe::FilmRecipe>::sse_encode(self.recipe, serializer);
        <String>::sse_encode(self.cube_lut_text, serializer);
        <String>::sse_encode(self.shadow_swatch_hex, serializer);
        <String>::sse_encode(self.midtone_swatch_hex, serializer);
        <String>::sse_encode(self.highlight_swatch_hex, serializer);
        <Vec<String>>::sse_encode(self.palette_hexes, serializer);
        <String>::sse_encode(self.summary, serializer);
        <f32>::sse_encode(self.estimated_contrast, serializer);
        <f32>::sse_encode(self.estimated_saturation, serializer);
        <f32>::sse_encode(self.estimated_grain, serializer);
    }
}

impl SseEncode for f32 {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        serializer.cursor.write_f32::<NativeEndian>(self).unwrap();
    }
}

impl SseEncode for [f32; 3] {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <Vec<f32>>::sse_encode(
            {
                let boxed: Box<[_]> = Box::new(self);
                boxed.into_vec()
            },
            serializer,
        );
    }
}

impl SseEncode for [f32; 4] {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <Vec<f32>>::sse_encode(
            {
                let boxed: Box<[_]> = Box::new(self);
                boxed.into_vec()
            },
            serializer,
        );
    }
}

impl SseEncode for [f32; 8] {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <Vec<f32>>::sse_encode(
            {
                let boxed: Box<[_]> = Box::new(self);
                boxed.into_vec()
            },
            serializer,
        );
    }
}

impl SseEncode for f64 {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        serializer.cursor.write_f64::<NativeEndian>(self).unwrap();
    }
}

impl SseEncode for crate::roll_character::FilmExpiry {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::roll_character::FilmExpiry::Fresh => 0,
                crate::roll_character::FilmExpiry::Expired5y => 1,
                crate::roll_character::FilmExpiry::Expired15y => 2,
                crate::roll_character::FilmExpiry::Expired30y => 3,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::presets::FilmFormatGauge {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::presets::FilmFormatGauge::StockDefault => 0,
                crate::presets::FilmFormatGauge::Super8 => 1,
                crate::presets::FilmFormatGauge::HalfFrame18x24 => 2,
                crate::presets::FilmFormatGauge::FullFrame35mm => 3,
                crate::presets::FilmFormatGauge::Medium6x45 => 4,
                crate::presets::FilmFormatGauge::Medium6x7 => 5,
                crate::presets::FilmFormatGauge::Large4x5 => 6,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::recipe::FilmRecipe {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.smart_awb, serializer);
        <f32>::sse_encode(self.temperature, serializer);
        <f32>::sse_encode(self.tint, serializer);
        <bool>::sse_encode(self.smart_exposure, serializer);
        <f32>::sse_encode(self.shadow_lift, serializer);
        <f32>::sse_encode(self.highlight_rolloff, serializer);
        <f32>::sse_encode(self.saturation, serializer);
        <f32>::sse_encode(self.contrast, serializer);
        <f32>::sse_encode(self.clarity, serializer);
        <f32>::sse_encode(self.sharpening, serializer);
        <f32>::sse_encode(self.denoise_chroma, serializer);
        <f32>::sse_encode(self.denoise_luma, serializer);
        <f32>::sse_encode(self.face_priority_weight, serializer);
        <f32>::sse_encode(self.vignette_amount, serializer);
        <f32>::sse_encode(self.hdr_intensity, serializer);
        <f32>::sse_encode(self.curves_midpoint, serializer);
        <f32>::sse_encode(self.light_leak_intensity, serializer);
        <f32>::sse_encode(self.halation_amount, serializer);
        <f32>::sse_encode(self.grain_amount, serializer);
        <f32>::sse_encode(self.grain_roughness, serializer);
        <f32>::sse_encode(self.grain_color_correlation, serializer);
        <f32>::sse_encode(self.chromatic_aberration_amount, serializer);
        <f32>::sse_encode(self.lens_distortion_amount, serializer);
        <u32>::sse_encode(self.iso, serializer);
        <u64>::sse_encode(self.exposure_time_ns, serializer);
        <f32>::sse_encode(self.exposure_compensation, serializer);
        <Option<crate::presets::FilmStockId>>::sse_encode(self.film_stock, serializer);
        <Vec<f32>>::sse_encode(self.color_matrix, serializer);
        <String>::sse_encode(self.name, serializer);
        <String>::sse_encode(self.author, serializer);
        <String>::sse_encode(self.description, serializer);
        <f32>::sse_encode(self.peaking_sensitivity, serializer);
        <crate::recipe::modes::FocusPeakingColor>::sse_encode(self.peaking_color, serializer);
        <crate::recipe::MonitoringOverlays>::sse_encode(self.overlays, serializer);
        <f32>::sse_encode(self.curves_toe_r, serializer);
        <f32>::sse_encode(self.curves_toe_g, serializer);
        <f32>::sse_encode(self.curves_toe_b, serializer);
        <f32>::sse_encode(self.curves_shoulder_r, serializer);
        <f32>::sse_encode(self.curves_shoulder_g, serializer);
        <f32>::sse_encode(self.curves_shoulder_b, serializer);
        <f32>::sse_encode(self.hsl_sat_reds, serializer);
        <f32>::sse_encode(self.hsl_sat_oranges, serializer);
        <f32>::sse_encode(self.hsl_sat_yellows, serializer);
        <f32>::sse_encode(self.hsl_sat_greens, serializer);
        <f32>::sse_encode(self.hsl_sat_cyans, serializer);
        <f32>::sse_encode(self.hsl_sat_blues, serializer);
        <f32>::sse_encode(self.hsl_sat_purples, serializer);
        <f32>::sse_encode(self.hsl_sat_magentas, serializer);
        <f32>::sse_encode(self.hsl_lum_reds, serializer);
        <f32>::sse_encode(self.hsl_lum_oranges, serializer);
        <f32>::sse_encode(self.hsl_lum_yellows, serializer);
        <f32>::sse_encode(self.hsl_lum_greens, serializer);
        <f32>::sse_encode(self.hsl_lum_cyans, serializer);
        <f32>::sse_encode(self.hsl_lum_blues, serializer);
        <f32>::sse_encode(self.hsl_lum_purples, serializer);
        <f32>::sse_encode(self.hsl_lum_magentas, serializer);
        <f32>::sse_encode(self.split_shadow_hue, serializer);
        <f32>::sse_encode(self.split_shadow_saturation, serializer);
        <f32>::sse_encode(self.split_highlight_hue, serializer);
        <f32>::sse_encode(self.split_highlight_saturation, serializer);
        <f32>::sse_encode(self.split_balance, serializer);
        <f32>::sse_encode(self.time, serializer);
        <crate::recipe::modes::SensorLogMode>::sse_encode(self.log_mode, serializer);
        <crate::recipe::modes::TonemapMode>::sse_encode(self.tonemap_mode, serializer);
        <f32>::sse_encode(self.black_level, serializer);
        <crate::recipe::modes::RecipeInputDomain>::sse_encode(self.is_raw, serializer);
        <crate::color_science::working_space::OutputColorSpace>::sse_encode(
            self.color_space,
            serializer,
        );
        <f32>::sse_encode(self.dpc_threshold, serializer);
        <f32>::sse_encode(self.gic_threshold, serializer);
        <f32>::sse_encode(self.lens_shading_r, serializer);
        <f32>::sse_encode(self.lens_shading_g, serializer);
        <f32>::sse_encode(self.lens_shading_b, serializer);
        <f32>::sse_encode(self.local_tonemap_strength, serializer);
        <crate::recipe::MonoContrastFilter>::sse_encode(self.mono_contrast_filter, serializer);
        <f32>::sse_encode(self.flare_anamorphic_streak, serializer);
        <crate::optics::types::AnamorphicCoating>::sse_encode(self.flare_streak_tint, serializer);
        <f32>::sse_encode(self.flare_ghost_intensity, serializer);
        <f32>::sse_encode(self.spectral_dispersion_amount, serializer);
        <crate::optics::types::ApertureBladeCount>::sse_encode(self.aperture_blades, serializer);
        <f32>::sse_encode(self.lens_distortion_k2, serializer);
        <crate::optics::types::AnamorphicDesqueeze>::sse_encode(self.desqueeze_ratio, serializer);
        <crate::optics::types::FramingAspectRatio>::sse_encode(self.framing_mask, serializer);
        <crate::optics::types::FramingMaskOpacity>::sse_encode(self.framing_mask_mode, serializer);
        <crate::color_science::toning::DarkroomToner>::sse_encode(self.darkroom_toner, serializer);
        <f32>::sse_encode(self.toner_intensity, serializer);
        <f32>::sse_encode(self.toner_balance, serializer);
        <f32>::sse_encode(self.hd_gamma, serializer);
        <f32>::sse_encode(self.hd_toe, serializer);
        <f32>::sse_encode(self.hd_shoulder, serializer);
        <crate::color_science::cross_processing::CrossProcessMode>::sse_encode(
            self.cross_process_mode,
            serializer,
        );
        <crate::color_science::solarization::SolarizationMode>::sse_encode(
            self.solarization_mode,
            serializer,
        );
        <f32>::sse_encode(self.solarization_intensity, serializer);
        <f32>::sse_encode(self.solarization_threshold, serializer);
        <crate::color_science::bleach_bypass::BleachBypassMode>::sse_encode(
            self.bleach_bypass_mode,
            serializer,
        );
        <f32>::sse_encode(self.bleach_bypass_intensity, serializer);
        <crate::color_science::infrared::InfraredMode>::sse_encode(self.infrared_mode, serializer);
        <f32>::sse_encode(self.infrared_intensity, serializer);
        <f32>::sse_encode(self.hsl_hue_red, serializer);
        <f32>::sse_encode(self.hsl_hue_orange, serializer);
        <f32>::sse_encode(self.hsl_hue_yellow, serializer);
        <f32>::sse_encode(self.hsl_hue_green, serializer);
        <f32>::sse_encode(self.hsl_hue_aqua, serializer);
        <f32>::sse_encode(self.hsl_hue_blue, serializer);
        <f32>::sse_encode(self.hsl_hue_purple, serializer);
        <f32>::sse_encode(self.hsl_hue_magenta, serializer);
        <crate::presets::FilmFormatGauge>::sse_encode(self.film_format_gauge, serializer);
        <f32>::sse_encode(self.capture_sharpening, serializer);
        <f32>::sse_encode(self.dir_coupler_strength, serializer);
        <bool>::sse_encode(self.negative_scan_inversion, serializer);
        <f32>::sse_encode(self.horizon_roll_deg, serializer);
        <f32>::sse_encode(self.keystone_pitch, serializer);
        <f32>::sse_encode(self.keystone_yaw, serializer);
        <f32>::sse_encode(self.default_exposure_ev, serializer);
        <f32>::sse_encode(self.awb_shift_kelvin, serializer);
        <f32>::sse_encode(self.awb_shift_tint, serializer);
        <f32>::sse_encode(self.defringe_amount, serializer);
        <f32>::sse_encode(self.moire_suppression, serializer);
        <f32>::sse_encode(self.diffusion_amount, serializer);
        <f32>::sse_encode(self.dehaze_amount, serializer);
        <f32>::sse_encode(self.hdr_headroom, serializer);
        <crate::recipe::LensCorrectionMode>::sse_encode(self.lens_correction, serializer);
        <f32>::sse_encode(self.stock_intensity, serializer);
        <crate::recipe::grading_extensions::ColorBalanceThreeWay>::sse_encode(
            self.color_balance_three_way,
            serializer,
        );
        <Vec<crate::recipe::grading_extensions::TargetedColorSlice>>::sse_encode(
            self.color_slices,
            serializer,
        );
        <Vec<crate::recipe::grading_extensions::SpotHealStroke>>::sse_encode(
            self.spot_heals,
            serializer,
        );
        <Vec<crate::recipe::local_layers::LocalAdjustmentLayer>>::sse_encode(
            self.local_layers,
            serializer,
        );
        <crate::color_science::diffusion_psf::OpticalMistProfile>::sse_encode(
            self.optical_mist_profile,
            serializer,
        );
        <f32>::sse_encode(self.optical_mist_strength, serializer);
        <f32>::sse_encode(self.optical_mist_scale, serializer);
        <f32>::sse_encode(self.optical_mist_warmth, serializer);
        <crate::color_science::spectral_filter::SpectralGlassFilter>::sse_encode(
            self.spectral_glass_filter,
            serializer,
        );
        <Option<crate::color_science::spectral_filter::SpectralCustomFilter>>::sse_encode(
            self.spectral_custom_filter,
            serializer,
        );
        <Option<crate::color_science::darkroom_chemistry::neg_scan::NegativeScanConfig>>::sse_encode(self.negative_scan_config, serializer);
        <crate::color_science::darkroom_chemistry::DirCouplerMode>::sse_encode(
            self.dir_coupler_mode,
            serializer,
        );
        <crate::color_science::spectral_emulsion::SpectralEmulsionMode>::sse_encode(
            self.spectral_emulsion_mode,
            serializer,
        );
        <Option<crate::color_science::spectral_emulsion::SpectralEnlargerConfig>>::sse_encode(
            self.spectral_enlarger_config,
            serializer,
        );
        <u32>::sse_encode(self.halation_bounces, serializer);
        <crate::recipe::optics_and_emulsion::HalationResponseMode>::sse_encode(
            self.halation_energy_conserving,
            serializer,
        );
        <f32>::sse_encode(self.halation_highlight_boost, serializer);
        <Option<crate::recipe::color_curves::ColorCurvesConfig>>::sse_encode(
            self.color_curves,
            serializer,
        );
        <crate::recipe::color_curves::GamutWarningSpace>::sse_encode(
            self.gamut_warning_space,
            serializer,
        );
        <crate::recipe::color_curves::ChannelIsolationMode>::sse_encode(
            self.channel_isolation_mode,
            serializer,
        );
        <crate::recipe::optics_and_emulsion::DehazeMode>::sse_encode(self.dehaze_mode, serializer);
        <Option<crate::recipe::optics_and_emulsion::GraduatedNdRecipe>>::sse_encode(
            self.graduated_nd,
            serializer,
        );
        <crate::recipe::optics_and_emulsion::LocalContrastMode>::sse_encode(
            self.local_contrast_mode,
            serializer,
        );
        <Option<crate::recipe::optics_and_emulsion::LocalLaplacianConfig>>::sse_encode(
            self.local_laplacian_config,
            serializer,
        );
        <crate::recipe::optics_and_emulsion::HighlightReconstructConfig>::sse_encode(
            self.highlight_reconstruct,
            serializer,
        );
        <f32>::sse_encode(self.vignette_midpoint, serializer);
        <f32>::sse_encode(self.vignette_feather, serializer);
    }
}
