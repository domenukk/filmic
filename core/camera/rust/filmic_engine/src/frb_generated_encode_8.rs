use super::*;

impl SseEncode for Vec<crate::api::ssot_recipe::edit_doc_api::FrbVideoGradeKeyframe> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <crate::api::ssot_recipe::edit_doc_api::FrbVideoGradeKeyframe>::sse_encode(
                item, serializer,
            );
        }
    }
}

impl SseEncode for Vec<crate::api::FrbWindowsCameraDevice> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <crate::api::FrbWindowsCameraDevice>::sse_encode(item, serializer);
        }
    }
}

impl SseEncode for Vec<crate::api::FrbWindowsCameraFormat> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <crate::api::FrbWindowsCameraFormat>::sse_encode(item, serializer);
        }
    }
}

impl SseEncode for Vec<crate::capture::af_tracking::HardwareFaceRect> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <crate::capture::af_tracking::HardwareFaceRect>::sse_encode(item, serializer);
        }
    }
}

impl SseEncode for Vec<crate::capture::lens::LensRoute> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <crate::capture::lens::LensRoute>::sse_encode(item, serializer);
        }
    }
}

impl SseEncode for Vec<Vec<u16>> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <Vec<u16>>::sse_encode(item, serializer);
        }
    }
}

impl SseEncode for Vec<Vec<u8>> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <Vec<u8>>::sse_encode(item, serializer);
        }
    }
}

impl SseEncode for Vec<crate::recipe::local_layers::LocalAdjustmentLayer> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <crate::recipe::local_layers::LocalAdjustmentLayer>::sse_encode(item, serializer);
        }
    }
}

impl SseEncode for Vec<crate::recipe::local_layers::MagicMaskSeed> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <crate::recipe::local_layers::MagicMaskSeed>::sse_encode(item, serializer);
        }
    }
}

impl SseEncode for Vec<crate::recipe::edit_document::modifiers::ModifierKind> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <crate::recipe::edit_document::modifiers::ModifierKind>::sse_encode(item, serializer);
        }
    }
}

impl SseEncode for Vec<crate::capture::lens::PhysicalCamera> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <crate::capture::lens::PhysicalCamera>::sse_encode(item, serializer);
        }
    }
}

impl SseEncode for Vec<f32> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <f32>::sse_encode(item, serializer);
        }
    }
}

impl SseEncode for Vec<u16> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <u16>::sse_encode(item, serializer);
        }
    }
}

impl SseEncode for Vec<u32> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <u32>::sse_encode(item, serializer);
        }
    }
}

impl SseEncode for Vec<u8> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <u8>::sse_encode(item, serializer);
        }
    }
}

impl SseEncode for Vec<crate::recipe::edit_document::selective_merge::RecipeCopyCategory> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <crate::recipe::edit_document::selective_merge::RecipeCopyCategory>::sse_encode(
                item, serializer,
            );
        }
    }
}

impl SseEncode for Vec<crate::recipe::color_curves::SplineControlPoint> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <crate::recipe::color_curves::SplineControlPoint>::sse_encode(item, serializer);
        }
    }
}

impl SseEncode for Vec<crate::recipe::grading_extensions::SpotHealStroke> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <crate::recipe::grading_extensions::SpotHealStroke>::sse_encode(item, serializer);
        }
    }
}

impl SseEncode for Vec<crate::capture::qr::thumbnails::StockCatalogThumbnail> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <crate::capture::qr::thumbnails::StockCatalogThumbnail>::sse_encode(item, serializer);
        }
    }
}

impl SseEncode for Vec<crate::recipe::grading_extensions::TargetedColorSlice> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <crate::recipe::grading_extensions::TargetedColorSlice>::sse_encode(item, serializer);
        }
    }
}

impl SseEncode for Vec<crate::scopes::WaveformColumn> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(self.len() as _, serializer);
        for item in self {
            <crate::scopes::WaveformColumn>::sse_encode(item, serializer);
        }
    }
}

impl SseEncode for crate::api::LiveViewfinderFrame {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <u32>::sse_encode(self.width, serializer);
        <u32>::sse_encode(self.height, serializer);
        <Vec<u8>>::sse_encode(self.graded_bmp_bytes, serializer);
        <Vec<u8>>::sse_encode(self.ungraded_bmp_bytes, serializer);
        <crate::scopes::FrameScopes>::sse_encode(self.scopes, serializer);
        <String>::sse_encode(self.execution_backend, serializer);
        <f32>::sse_encode(self.processing_time_ms, serializer);
    }
}

impl SseEncode for crate::api::viewfinder::LiveViewfinderFrameRequest {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <crate::scopes::SyntheticScenePreset>::sse_encode(self.scene, serializer);
        <u32>::sse_encode(self.width, serializer);
        <u32>::sse_encode(self.height, serializer);
        <crate::recipe::FilmRecipe>::sse_encode(self.recipe, serializer);
        <Option<crate::presets::FilmStockId>>::sse_encode(self.stock_id, serializer);
        <u32>::sse_encode(self.iso, serializer);
        <f32>::sse_encode(self.shutter_speed_s, serializer);
        <f32>::sse_encode(self.focus_distance_m, serializer);
        <f32>::sse_encode(self.time_sec, serializer);
        <bool>::sse_encode(self.use_bayer_raw_pipeline, serializer);
    }
}

impl SseEncode for crate::recipe::local_layers::LocalAdjustmentLayer {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.enabled, serializer);
        <crate::recipe::local_layers::LocalMaskKind>::sse_encode(self.kind, serializer);
        <f32>::sse_encode(self.opacity, serializer);
        <bool>::sse_encode(self.invert, serializer);
        <bool>::sse_encode(self.show_mask_overlay, serializer);
        <f32>::sse_encode(self.feather, serializer);
        <f32>::sse_encode(self.selectivity, serializer);
        <f32>::sse_encode(self.start_x, serializer);
        <f32>::sse_encode(self.start_y, serializer);
        <f32>::sse_encode(self.end_x, serializer);
        <f32>::sse_encode(self.end_y, serializer);
        <f32>::sse_encode(self.center_x, serializer);
        <f32>::sse_encode(self.center_y, serializer);
        <f32>::sse_encode(self.radius_x, serializer);
        <f32>::sse_encode(self.radius_y, serializer);
        <f32>::sse_encode(self.luma_min, serializer);
        <f32>::sse_encode(self.luma_max, serializer);
        <Vec<crate::recipe::local_layers::MagicMaskSeed>>::sse_encode(self.seeds, serializer);
        <f32>::sse_encode(self.exposure_ev, serializer);
        <f32>::sse_encode(self.contrast, serializer);
        <f32>::sse_encode(self.highlights, serializer);
        <f32>::sse_encode(self.shadows, serializer);
        <f32>::sse_encode(self.temp_shift, serializer);
        <f32>::sse_encode(self.tint_shift, serializer);
        <f32>::sse_encode(self.saturation, serializer);
        <f32>::sse_encode(self.clarity, serializer);
        <f32>::sse_encode(self.dehaze, serializer);
    }
}

impl SseEncode for crate::recipe::optics_and_emulsion::LocalContrastMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::recipe::optics_and_emulsion::LocalContrastMode::EdgeAwarePyramid => 0,
                crate::recipe::optics_and_emulsion::LocalContrastMode::FastLocalLaplacian => 1,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::recipe::optics_and_emulsion::LocalLaplacianConfig {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f32>::sse_encode(self.detail_fine, serializer);
        <f32>::sse_encode(self.detail_medium, serializer);
        <f32>::sse_encode(self.detail_coarse, serializer);
        <f32>::sse_encode(self.edge_sigma, serializer);
        <f32>::sse_encode(self.shadow_lift, serializer);
        <f32>::sse_encode(self.highlight_pull, serializer);
    }
}

impl SseEncode for crate::recipe::local_layers::LocalMaskKind {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::recipe::local_layers::LocalMaskKind::MagicSelect => 0,
                crate::recipe::local_layers::LocalMaskKind::SkyAuto => 1,
                crate::recipe::local_layers::LocalMaskKind::SkinAuto => 2,
                crate::recipe::local_layers::LocalMaskKind::LinearGradient => 3,
                crate::recipe::local_layers::LocalMaskKind::RadialGradient => 4,
                crate::recipe::local_layers::LocalMaskKind::LumaRange => 5,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::api::loupe_roi::LoupeRoiCropResult {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <u32>::sse_encode(self.width, serializer);
        <u32>::sse_encode(self.height, serializer);
        <u32>::sse_encode(self.full_width, serializer);
        <u32>::sse_encode(self.full_height, serializer);
        <Vec<u8>>::sse_encode(self.bmp_bytes, serializer);
    }
}

impl SseEncode for crate::color_science::aces_cct::LutHeaderProfile {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::color_science::aces_cct::LutHeaderProfile::Standard => 0,
                crate::color_science::aces_cct::LutHeaderProfile::LumixRealTimeVLog => 1,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::color_science::aces_cct::LutInputSpace {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::color_science::aces_cct::LutInputSpace::Srgb => 0,
                crate::color_science::aces_cct::LutInputSpace::LinearRec2020 => 1,
                crate::color_science::aces_cct::LutInputSpace::AcesCct => 2,
                crate::color_science::aces_cct::LutInputSpace::AppleLog => 3,
                crate::color_science::aces_cct::LutInputSpace::HlgBt2408 => 4,
                crate::color_science::aces_cct::LutInputSpace::SonySLog3 => 5,
                crate::color_science::aces_cct::LutInputSpace::FujiFLog2 => 6,
                crate::color_science::aces_cct::LutInputSpace::PanasonicVLog => 7,
                crate::color_science::aces_cct::LutInputSpace::ArriLogC3 => 8,
                crate::color_science::aces_cct::LutInputSpace::ArriLogC4 => 9,
                crate::color_science::aces_cct::LutInputSpace::RedLog3G10 => 10,
                crate::color_science::aces_cct::LutInputSpace::DaVinciIntermediate => 11,
                crate::color_science::aces_cct::LutInputSpace::FilmLightTLog => 12,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::recipe::local_layers::MagicMaskSeed {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f32>::sse_encode(self.x, serializer);
        <f32>::sse_encode(self.y, serializer);
        <bool>::sse_encode(self.is_positive, serializer);
    }
}

impl SseEncode for crate::api::manifest::ManifestCodecError {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <crate::api::manifest::ManifestCodecErrorKind>::sse_encode(self.kind, serializer);
        <String>::sse_encode(self.detail, serializer);
    }
}

impl SseEncode for crate::api::manifest::ManifestCodecErrorKind {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::api::manifest::ManifestCodecErrorKind::MalformedJson => 0,
                crate::api::manifest::ManifestCodecErrorKind::MissingFormatVersion => 1,
                crate::api::manifest::ManifestCodecErrorKind::UnsupportedFormatVersion => 2,
                crate::api::manifest::ManifestCodecErrorKind::InvalidSchema => 3,
                crate::api::manifest::ManifestCodecErrorKind::InvalidManifest => 4,
                crate::api::manifest::ManifestCodecErrorKind::EncodeFailed => 5,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::capture::exposure_limits::MeteredExposureInput {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f64>::sse_encode(self.shutter_s, serializer);
        <u32>::sse_encode(self.iso, serializer);
        <f32>::sse_encode(self.focal_length_mm, serializer);
    }
}

impl SseEncode for crate::recipe::edit_document::modifiers::ModifierBlendMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::recipe::edit_document::modifiers::ModifierBlendMode::RelativeDelta => 0,
                crate::recipe::edit_document::modifiers::ModifierBlendMode::Override => 1,
                crate::recipe::edit_document::modifiers::ModifierBlendMode::StripToZero => 2,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::recipe::edit_document::modifiers::ModifierKind {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::recipe::edit_document::modifiers::ModifierKind::FilmGrain => 0,
                crate::recipe::edit_document::modifiers::ModifierKind::Halation => 1,
                crate::recipe::edit_document::modifiers::ModifierKind::OpticalMist => 2,
                crate::recipe::edit_document::modifiers::ModifierKind::GlassDiffusion => 3,
                crate::recipe::edit_document::modifiers::ModifierKind::SpectralGlass => 4,
                crate::recipe::edit_document::modifiers::ModifierKind::MonoContrastGlass => 5,
                crate::recipe::edit_document::modifiers::ModifierKind::Infrared => 6,
                crate::recipe::edit_document::modifiers::ModifierKind::LightLeak => 7,
                crate::recipe::edit_document::modifiers::ModifierKind::Vignette => 8,
                crate::recipe::edit_document::modifiers::ModifierKind::LensFlare => 9,
                crate::recipe::edit_document::modifiers::ModifierKind::Clarity => 10,
                crate::recipe::edit_document::modifiers::ModifierKind::Dehaze => 11,
                crate::recipe::edit_document::modifiers::ModifierKind::Denoise => 12,
                crate::recipe::edit_document::modifiers::ModifierKind::PushPull => 13,
                crate::recipe::edit_document::modifiers::ModifierKind::CrossProcess => 14,
                crate::recipe::edit_document::modifiers::ModifierKind::BleachBypass => 15,
                crate::recipe::edit_document::modifiers::ModifierKind::PaperToner => 16,
                crate::recipe::edit_document::modifiers::ModifierKind::Solarization => 17,
                crate::recipe::edit_document::modifiers::ModifierKind::CustomCubeLut => 18,
                crate::recipe::edit_document::modifiers::ModifierKind::PrintFrame => 19,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::recipe::edit_document::modifiers::ModifierMediaSupport {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::recipe::edit_document::modifiers::ModifierMediaSupport::PhotoAndVideo => 0,
                crate::recipe::edit_document::modifiers::ModifierMediaSupport::StillPhotoOnly => 1,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::recipe::edit_document::modifiers::ModifierStageScope {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::recipe::edit_document::modifiers::ModifierStageScope::LensAttachment => 0,
                crate::recipe::edit_document::modifiers::ModifierStageScope::LabProcess => 1,
                crate::recipe::edit_document::modifiers::ModifierStageScope::TextureAndDetail => 2,
                crate::recipe::edit_document::modifiers::ModifierStageScope::FinishOverlay => 3,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::recipe::MonitoringOverlays {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.zebra_stripes_enabled, serializer);
        <bool>::sse_encode(self.false_color_enabled, serializer);
        <bool>::sse_encode(self.waveform_enabled, serializer);
    }
}

impl SseEncode for crate::recipe::MonoContrastFilter {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::recipe::MonoContrastFilter::None => 0,
                crate::recipe::MonoContrastFilter::Yellow => 1,
                crate::recipe::MonoContrastFilter::Orange => 2,
                crate::recipe::MonoContrastFilter::Red => 3,
                crate::recipe::MonoContrastFilter::Green => 4,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::pipeline::multi_exposure::MultiExposureBlendMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::pipeline::multi_exposure::MultiExposureBlendMode::Additive => 0,
                crate::pipeline::multi_exposure::MultiExposureBlendMode::Average => 1,
                crate::pipeline::multi_exposure::MultiExposureBlendMode::Darken => 2,
                crate::pipeline::multi_exposure::MultiExposureBlendMode::Lighten => 3,
                crate::pipeline::multi_exposure::MultiExposureBlendMode::Screen => 4,
                crate::pipeline::multi_exposure::MultiExposureBlendMode::Multiply => 5,
                crate::pipeline::multi_exposure::MultiExposureBlendMode::Photometric => 6,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::recipe::edit_document::NegativeDevelopState {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <u32>::sse_encode(self.iso, serializer);
        <u64>::sse_encode(self.exposure_time_ns, serializer);
        <f32>::sse_encode(self.black_level, serializer);
        <f32>::sse_encode(self.dpc_threshold, serializer);
        <f32>::sse_encode(self.gic_threshold, serializer);
        <crate::recipe::optics_and_emulsion::HighlightReconstructConfig>::sse_encode(
            self.highlight_reconstruct,
            serializer,
        );
        <f32>::sse_encode(self.lens_shading_r, serializer);
        <f32>::sse_encode(self.lens_shading_g, serializer);
        <f32>::sse_encode(self.lens_shading_b, serializer);
        <f32>::sse_encode(self.face_priority_weight, serializer);
        <f32>::sse_encode(self.time, serializer);
        <crate::recipe::modes::SensorLogMode>::sse_encode(self.log_mode, serializer);
        <crate::recipe::modes::RecipeInputDomain>::sse_encode(self.is_raw, serializer);
        <crate::color_science::working_space::OutputColorSpace>::sse_encode(
            self.color_space,
            serializer,
        );
        <bool>::sse_encode(self.negative_scan_inversion, serializer);
        <Option<crate::color_science::darkroom_chemistry::neg_scan::NegativeScanConfig>>::sse_encode(self.negative_scan_config, serializer);
        <bool>::sse_encode(self.smart_awb, serializer);
        <f32>::sse_encode(self.temperature, serializer);
        <f32>::sse_encode(self.tint, serializer);
        <bool>::sse_encode(self.smart_exposure, serializer);
        <f32>::sse_encode(self.exposure_compensation, serializer);
        <f32>::sse_encode(self.shadow_lift, serializer);
        <f32>::sse_encode(self.highlight_rolloff, serializer);
        <f32>::sse_encode(self.hdr_intensity, serializer);
        <f32>::sse_encode(self.local_tonemap_strength, serializer);
        <f32>::sse_encode(self.denoise_luma, serializer);
        <f32>::sse_encode(self.denoise_chroma, serializer);
        <f32>::sse_encode(self.sharpening, serializer);
        <f32>::sse_encode(self.capture_sharpening, serializer);
        <f32>::sse_encode(self.defringe_amount, serializer);
        <f32>::sse_encode(self.moire_suppression, serializer);
        <f32>::sse_encode(self.chromatic_aberration_amount, serializer);
        <f32>::sse_encode(self.lens_distortion_amount, serializer);
        <f32>::sse_encode(self.lens_distortion_k2, serializer);
        <crate::recipe::LensCorrectionMode>::sse_encode(self.lens_correction, serializer);
        <crate::optics::types::FramingAspectRatio>::sse_encode(self.framing_mask, serializer);
        <crate::optics::types::FramingMaskOpacity>::sse_encode(self.framing_mask_mode, serializer);
        <crate::optics::types::AnamorphicDesqueeze>::sse_encode(self.desqueeze_ratio, serializer);
        <f32>::sse_encode(self.horizon_roll_deg, serializer);
        <f32>::sse_encode(self.keystone_pitch, serializer);
        <f32>::sse_encode(self.keystone_yaw, serializer);
        <f32>::sse_encode(self.peaking_sensitivity, serializer);
        <crate::recipe::modes::FocusPeakingColor>::sse_encode(self.peaking_color, serializer);
        <crate::recipe::MonitoringOverlays>::sse_encode(self.overlays, serializer);
        <Vec<crate::recipe::grading_extensions::SpotHealStroke>>::sse_encode(
            self.spot_heals,
            serializer,
        );
        <Vec<crate::recipe::local_layers::LocalAdjustmentLayer>>::sse_encode(
            self.local_layers,
            serializer,
        );
        <Vec<crate::recipe::grading_extensions::TargetedColorSlice>>::sse_encode(
            self.color_slices,
            serializer,
        );
    }
}

impl SseEncode for crate::color_science::spectral_emulsion::profiles::NegativeEmulsionProfile {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(match self {crate::color_science::spectral_emulsion::profiles::NegativeEmulsionProfile::BalancedColorNeg => { 0 }
crate::color_science::spectral_emulsion::profiles::NegativeEmulsionProfile::PortraitSoftNeg => { 1 }
crate::color_science::spectral_emulsion::profiles::NegativeEmulsionProfile::VividColorNeg => { 2 }
crate::color_science::spectral_emulsion::profiles::NegativeEmulsionProfile::TungstenCineNeg => { 3 }
 _ => { unimplemented!(""); }}, serializer);
    }
}

impl SseEncode for crate::color_science::darkroom_chemistry::neg_scan::NegativeScanConfig {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.enabled, serializer);
        <[f32; 3]>::sse_encode(self.dmin_rgb, serializer);
        <f32>::sse_encode(self.density_offset, serializer);
        <f32>::sse_encode(self.d_max, serializer);
        <f32>::sse_encode(self.paper_gamma, serializer);
        <f32>::sse_encode(self.print_exposure, serializer);
        <f32>::sse_encode(self.paper_toe, serializer);
        <f32>::sse_encode(self.paper_shoulder, serializer);
    }
}

impl SseEncode for Option<String> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <String>::sse_encode(value, serializer);
        }
    }
}

impl SseEncode for Option<crate::pipeline::dng::archival::ArchivalDngReport> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <crate::pipeline::dng::archival::ArchivalDngReport>::sse_encode(value, serializer);
        }
    }
}

impl SseEncode for Option<crate::capture::exif_xmp::timestamp::CaptureTimestamp> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <crate::capture::exif_xmp::timestamp::CaptureTimestamp>::sse_encode(value, serializer);
        }
    }
}

impl SseEncode for Option<crate::api::ssot_camera::CloseFocusHandoffResult> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <crate::api::ssot_camera::CloseFocusHandoffResult>::sse_encode(value, serializer);
        }
    }
}

impl SseEncode for Option<crate::recipe::color_curves::ColorCurvesConfig> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <crate::recipe::color_curves::ColorCurvesConfig>::sse_encode(value, serializer);
        }
    }
}

impl SseEncode for Option<f32> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <f32>::sse_encode(value, serializer);
        }
    }
}

impl SseEncode for Option<f64> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <f64>::sse_encode(value, serializer);
        }
    }
}

impl SseEncode for Option<crate::recipe::FilmRecipe> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <crate::recipe::FilmRecipe>::sse_encode(value, serializer);
        }
    }
}

impl SseEncode for Option<crate::presets::FilmStockId> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <crate::presets::FilmStockId>::sse_encode(value, serializer);
        }
    }
}

impl SseEncode for Option<crate::scopes::FrameScopes> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <crate::scopes::FrameScopes>::sse_encode(value, serializer);
        }
    }
}

impl SseEncode for Option<crate::api::lut_export::FrbLutExportQaSummary> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <crate::api::lut_export::FrbLutExportQaSummary>::sse_encode(value, serializer);
        }
    }
}

impl SseEncode for Option<crate::recipe::color_curves::FreeformSplineCurve> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <crate::recipe::color_curves::FreeformSplineCurve>::sse_encode(value, serializer);
        }
    }
}

impl SseEncode for Option<crate::capture::gps::GpsCoordinates> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <crate::capture::gps::GpsCoordinates>::sse_encode(value, serializer);
        }
    }
}

impl SseEncode for Option<crate::recipe::optics_and_emulsion::GraduatedNdRecipe> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <crate::recipe::optics_and_emulsion::GraduatedNdRecipe>::sse_encode(value, serializer);
        }
    }
}

impl SseEncode for Option<crate::capture::lens::LensRoute> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <crate::capture::lens::LensRoute>::sse_encode(value, serializer);
        }
    }
}

impl SseEncode for Option<crate::recipe::optics_and_emulsion::LocalLaplacianConfig> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <crate::recipe::optics_and_emulsion::LocalLaplacianConfig>::sse_encode(
                value, serializer,
            );
        }
    }
}

impl SseEncode for Option<crate::color_science::darkroom_chemistry::neg_scan::NegativeScanConfig> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <crate::color_science::darkroom_chemistry::neg_scan::NegativeScanConfig>::sse_encode(
                value, serializer,
            );
        }
    }
}

impl SseEncode for Option<crate::capture::finishing::PreviewExposureMatch> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <crate::capture::finishing::PreviewExposureMatch>::sse_encode(value, serializer);
        }
    }
}

impl SseEncode for Option<crate::capture::qr::QrScanDetection> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <crate::capture::qr::QrScanDetection>::sse_encode(value, serializer);
        }
    }
}

impl SseEncode for Option<crate::api::RawMetadataInfo> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <crate::api::RawMetadataInfo>::sse_encode(value, serializer);
        }
    }
}

impl SseEncode for Option<crate::color_science::spectral_filter::SpectralCustomFilter> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <crate::color_science::spectral_filter::SpectralCustomFilter>::sse_encode(
                value, serializer,
            );
        }
    }
}

impl SseEncode for Option<crate::color_science::spectral_emulsion::SpectralEnlargerConfig> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <crate::color_science::spectral_emulsion::SpectralEnlargerConfig>::sse_encode(
                value, serializer,
            );
        }
    }
}

impl SseEncode for Option<u32> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <u32>::sse_encode(value, serializer);
        }
    }
}

impl SseEncode for Option<u64> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <u64>::sse_encode(value, serializer);
        }
    }
}

impl SseEncode for Option<[f32; 8]> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <[f32; 8]>::sse_encode(value, serializer);
        }
    }
}

impl SseEncode for Option<Vec<u8>> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <bool>::sse_encode(self.is_some(), serializer);
        if let Some(value) = self {
            <Vec<u8>>::sse_encode(value, serializer);
        }
    }
}

impl SseEncode for crate::color_science::diffusion_psf::OpticalMistProfile {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::color_science::diffusion_psf::OpticalMistProfile::ClassicMist => 0,
                crate::color_science::diffusion_psf::OpticalMistProfile::SoftMicro => 1,
                crate::color_science::diffusion_psf::OpticalMistProfile::WarmHalo => 2,
                crate::color_science::diffusion_psf::OpticalMistProfile::AtmosphericBloom => 3,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::color_science::working_space::OutputColorSpace {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::color_science::working_space::OutputColorSpace::Srgb => 0,
                crate::color_science::working_space::OutputColorSpace::DisplayP3 => 1,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::capture::finishing::OutputResolution {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::capture::finishing::OutputResolution::Native => 0,
                crate::capture::finishing::OutputResolution::Mp24 => 1,
                crate::capture::finishing::OutputResolution::Mp16 => 2,
                crate::capture::finishing::OutputResolution::Mp12 => 3,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::capture::header_inspect::ParsedPhotoExifInfo {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <Option<String>>::sse_encode(self.make, serializer);
        <Option<String>>::sse_encode(self.model, serializer);
        <Option<String>>::sse_encode(self.lens_model, serializer);
        <Option<f64>>::sse_encode(self.aperture_f_number, serializer);
        <Option<u32>>::sse_encode(self.iso, serializer);
        <Option<f64>>::sse_encode(self.shutter_speed_s, serializer);
        <Option<f64>>::sse_encode(self.focal_length_mm, serializer);
        <Option<f64>>::sse_encode(self.focal_length_35mm_equiv, serializer);
        <Option<f64>>::sse_encode(self.effective_focal_length_mm, serializer);
        <Option<crate::capture::exif_xmp::timestamp::CaptureTimestamp>>::sse_encode(
            self.capture_timestamp,
            serializer,
        );
        <Option<crate::capture::gps::GpsCoordinates>>::sse_encode(self.gps, serializer);
    }
}
