use super::*;

impl SseEncode for crate::api::ssot_recipe::edit_doc_api::PhotoAutoSolveOutcome {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <crate::api::ssot_recipe::edit_doc_api::FrbPhotoEditDocument>::sse_encode(
            self.document,
            serializer,
        );
        <crate::recipe::FilmRecipe>::sse_encode(self.compiled_recipe, serializer);
        <crate::recipe::edit_document::auto_solve::AutoSolveResult>::sse_encode(
            self.result,
            serializer,
        );
    }
}

impl SseEncode for crate::color_science::photo_encoder::PhotoDeliveryFormat {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::color_science::photo_encoder::PhotoDeliveryFormat::Jpeg => 0,
                crate::color_science::photo_encoder::PhotoDeliveryFormat::Webp => 1,
                crate::color_science::photo_encoder::PhotoDeliveryFormat::Jxl => 2,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::capture::photo_frame::PhotoFrameSpec {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <crate::capture::photo_frame::PhotoFrameStyle>::sse_encode(self.style, serializer);
        <String>::sse_encode(self.film_simulation, serializer);
        <String>::sse_encode(self.stock_code, serializer);
        <f32>::sse_encode(self.focal_length_mm, serializer);
        <f32>::sse_encode(self.aperture_f_number, serializer);
        <f64>::sse_encode(self.shutter_speed_s, serializer);
        <u32>::sse_encode(self.iso, serializer);
        <String>::sse_encode(self.caption_label, serializer);
        <bool>::sse_encode(self.show_film_simulation, serializer);
        <bool>::sse_encode(self.show_exposure_metadata, serializer);
        <bool>::sse_encode(self.show_caption_label, serializer);
    }
}

impl SseEncode for crate::capture::photo_frame::PhotoFrameStyle {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::capture::photo_frame::PhotoFrameStyle::None => 0,
                crate::capture::photo_frame::PhotoFrameStyle::GalleryWhite => 1,
                crate::capture::photo_frame::PhotoFrameStyle::ObsidianMatte => 2,
                crate::capture::photo_frame::PhotoFrameStyle::InstantCaption => 3,
                crate::capture::photo_frame::PhotoFrameStyle::FilmRebate35mm => 4,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::api::capture::metadata_edit::PhotoMetadataRestampRequest {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <String>::sse_encode(self.make, serializer);
        <String>::sse_encode(self.model, serializer);
        <String>::sse_encode(self.lens_model, serializer);
        <f64>::sse_encode(self.shutter_speed_s, serializer);
        <u32>::sse_encode(self.iso, serializer);
        <f32>::sse_encode(self.focal_length_mm, serializer);
        <u16>::sse_encode(self.focal_length_35mm_equiv, serializer);
        <Option<f64>>::sse_encode(self.aperture_f_number, serializer);
        <Option<crate::capture::exif_xmp::timestamp::CaptureTimestamp>>::sse_encode(
            self.capture_timestamp,
            serializer,
        );
        <Option<crate::capture::gps::GpsCoordinates>>::sse_encode(self.gps, serializer);
        <Option<String>>::sse_encode(self.user_caption, serializer);
        <crate::recipe::FilmRecipe>::sse_encode(self.recipe, serializer);
        <Option<crate::presets::FilmStockId>>::sse_encode(self.stock_id, serializer);
    }
}

impl SseEncode for crate::capture::lens::PhysicalCamera {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <String>::sse_encode(self.camera_id, serializer);
        <f32>::sse_encode(self.focal_length_mm, serializer);
        <f32>::sse_encode(self.sensor_width_mm, serializer);
        <f32>::sse_encode(self.sensor_height_mm, serializer);
        <u32>::sse_encode(self.pixel_width, serializer);
        <u32>::sse_encode(self.pixel_height, serializer);
    }
}

impl SseEncode for crate::capture::transform::PixelRect {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <u32>::sse_encode(self.x, serializer);
        <u32>::sse_encode(self.y, serializer);
        <u32>::sse_encode(self.width, serializer);
        <u32>::sse_encode(self.height, serializer);
    }
}

impl SseEncode for crate::capture::transform::PixelSize {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <u32>::sse_encode(self.width, serializer);
        <u32>::sse_encode(self.height, serializer);
    }
}

impl SseEncode for crate::capture::finishing::PreviewExposureMatch {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f32>::sse_encode(self.target_mean_luma_ire, serializer);
        <f32>::sse_encode(self.preview_recipe_offset_ev, serializer);
        <Option<f32>>::sse_encode(self.target_luma_std_ire, serializer);
    }
}

impl SseEncode for crate::capture::view_transform::PreviewFit {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::capture::view_transform::PreviewFit::Cover => 0,
                crate::capture::view_transform::PreviewFit::Contain => 1,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::color_science::spectral_emulsion::profiles::PrintPaperProfile {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(match self {crate::color_science::spectral_emulsion::profiles::PrintPaperProfile::StandardPrint => { 0 }
crate::color_science::spectral_emulsion::profiles::PrintPaperProfile::PortraitSoftPrint => { 1 }
crate::color_science::spectral_emulsion::profiles::PrintPaperProfile::DisplayGlossPrint => { 2 }
crate::color_science::spectral_emulsion::profiles::PrintPaperProfile::WarmFiberPrint => { 3 }
crate::color_science::spectral_emulsion::profiles::PrintPaperProfile::DirectNegativeScan => { 4 }
 _ => { unimplemented!(""); }}, serializer);
    }
}

impl SseEncode for crate::roll_character::PushPull {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::roll_character::PushPull::Pull1 => 0,
                crate::roll_character::PushPull::BoxSpeed => 1,
                crate::roll_character::PushPull::Push1 => 2,
                crate::roll_character::PushPull::Push2 => 3,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::capture::qr::QrMatrix {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <u32>::sse_encode(self.width, serializer);
        <Vec<u8>>::sse_encode(self.modules, serializer);
    }
}

impl SseEncode for crate::capture::qr::QrPayloadKind {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::capture::qr::QrPayloadKind::FilmicRecipe => 0,
                crate::capture::qr::QrPayloadKind::WebUrl => 1,
                crate::capture::qr::QrPayloadKind::Mailto => 2,
                crate::capture::qr::QrPayloadKind::Tel => 3,
                crate::capture::qr::QrPayloadKind::PlainText => 4,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::capture::qr::QrScanDetection {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <String>::sse_encode(self.payload, serializer);
        <crate::capture::qr::QrPayloadKind>::sse_encode(self.kind, serializer);
        <String>::sse_encode(self.display_label, serializer);
        <String>::sse_encode(self.subtitle, serializer);
        <Option<String>>::sse_encode(self.recipe_json, serializer);
        <[f32; 4]>::sse_encode(self.bounds_norm, serializer);
    }
}

impl SseEncode for crate::scopes::RangefinderPatchState {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f32>::sse_encode(self.offset_norm, serializer);
        <f32>::sse_encode(self.current_sharpness, serializer);
        <f32>::sse_encode(self.peak_sharpness, serializer);
        <bool>::sse_encode(self.aligned, serializer);
    }
}

impl SseEncode for crate::api::RawMetadataInfo {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <String>::sse_encode(self.make, serializer);
        <String>::sse_encode(self.model, serializer);
        <u32>::sse_encode(self.width, serializer);
        <u32>::sse_encode(self.height, serializer);
        <String>::sse_encode(self.cfa_pattern, serializer);
        <Vec<f32>>::sse_encode(self.wb_coeffs, serializer);
        <Vec<u16>>::sse_encode(self.black_levels, serializer);
        <Vec<u16>>::sse_encode(self.white_levels, serializer);
    }
}

impl SseEncode for crate::recipe::edit_document::selective_merge::RecipeCopyCategory {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(match self {crate::recipe::edit_document::selective_merge::RecipeCopyCategory::FilmStockAndColor => { 0 }
crate::recipe::edit_document::selective_merge::RecipeCopyCategory::FiltersAndEffects => { 1 }
crate::recipe::edit_document::selective_merge::RecipeCopyCategory::ExposureAndWb => { 2 }
crate::recipe::edit_document::selective_merge::RecipeCopyCategory::DenoiseAndSharpening => { 3 }
crate::recipe::edit_document::selective_merge::RecipeCopyCategory::PointColor => { 4 }
crate::recipe::edit_document::selective_merge::RecipeCopyCategory::GeometryAndCrop => { 5 }
crate::recipe::edit_document::selective_merge::RecipeCopyCategory::LocalMasks => { 6 }
crate::recipe::edit_document::selective_merge::RecipeCopyCategory::SpotHeals => { 7 }
 _ => { unimplemented!(""); }}, serializer);
    }
}

impl SseEncode for crate::recipe::modes::RecipeInputDomain {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::recipe::modes::RecipeInputDomain::Rgb => 0,
                crate::recipe::modes::RecipeInputDomain::Raw => 1,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::capture::qr::card::RecipeQrCardStyle {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::capture::qr::card::RecipeQrCardStyle::Obsidian => 0,
                crate::capture::qr::card::RecipeQrCardStyle::GalleryWhite => 1,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for (u32, u32) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <u32>::sse_encode(self.0, serializer);
        <u32>::sse_encode(self.1, serializer);
    }
}

impl SseEncode for crate::roll_character::RollCharacter {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <u64>::sse_encode(self.batch_seed, serializer);
        <crate::roll_character::FilmExpiry>::sse_encode(self.expiry, serializer);
        <crate::roll_character::PushPull>::sse_encode(self.push_pull, serializer);
        <bool>::sse_encode(self.authentic_leader, serializer);
    }
}

impl SseEncode for crate::color_science::advanced_color::SampledPhotoColor {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <u8>::sse_encode(self.srgb_r, serializer);
        <u8>::sse_encode(self.srgb_g, serializer);
        <u8>::sse_encode(self.srgb_b, serializer);
        <String>::sse_encode(self.hex, serializer);
        <f32>::sse_encode(self.oklch_l, serializer);
        <f32>::sse_encode(self.oklch_c, serializer);
        <f32>::sse_encode(self.oklch_h_deg, serializer);
        <f32>::sse_encode(self.suggested_temperature_k, serializer);
        <f32>::sse_encode(self.suggested_tint, serializer);
    }
}

impl SseEncode for crate::capture::exposure_limits::SensorExposureCapabilities {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f64>::sse_encode(self.min_shutter_s, serializer);
        <f64>::sse_encode(self.max_shutter_s, serializer);
        <u32>::sse_encode(self.min_iso, serializer);
        <u32>::sse_encode(self.max_iso, serializer);
    }
}

impl SseEncode for crate::recipe::modes::SensorLogMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::recipe::modes::SensorLogMode::LinearScene => 0,
                crate::recipe::modes::SensorLogMode::FilmicLog2 => 1,
                crate::recipe::modes::SensorLogMode::AcesCct => 2,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::capture::view_transform::SensorRegion {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <u32>::sse_encode(self.left, serializer);
        <u32>::sse_encode(self.top, serializer);
        <u32>::sse_encode(self.right, serializer);
        <u32>::sse_encode(self.bottom, serializer);
        <u32>::sse_encode(self.center_x, serializer);
        <u32>::sse_encode(self.center_y, serializer);
        <f32>::sse_encode(self.norm_x, serializer);
        <f32>::sse_encode(self.norm_y, serializer);
    }
}

impl SseEncode for crate::color_science::solarization::SolarizationMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::color_science::solarization::SolarizationMode::None => 0,
                crate::color_science::solarization::SolarizationMode::Subtle => 1,
                crate::color_science::solarization::SolarizationMode::Dramatic => 2,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::color_science::spectral_filter::SpectralCustomFilter {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <crate::color_science::spectral_filter::SpectralFilterShape>::sse_encode(
            self.shape, serializer,
        );
        <f32>::sse_encode(self.lo_nm, serializer);
        <f32>::sse_encode(self.hi_nm, serializer);
        <f32>::sse_encode(self.lo_roll_nm, serializer);
        <f32>::sse_encode(self.hi_roll_nm, serializer);
        <f32>::sse_encode(self.floor, serializer);
        <f32>::sse_encode(self.strength, serializer);
        <bool>::sse_encode(self.compensate_exposure, serializer);
    }
}

impl SseEncode for crate::color_science::spectral_emulsion::SpectralEmulsionMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(match self {crate::color_science::spectral_emulsion::SpectralEmulsionMode::Standard => { 0 }
crate::color_science::spectral_emulsion::SpectralEmulsionMode::AnalyticalPrintCascade => { 1 }
crate::color_science::spectral_emulsion::SpectralEmulsionMode::Spectral41BandCascade => { 2 }
 _ => { unimplemented!(""); }}, serializer);
    }
}

impl SseEncode for crate::color_science::spectral_emulsion::SpectralEnlargerConfig {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f32>::sse_encode(self.filter_c, serializer);
        <f32>::sse_encode(self.filter_m, serializer);
        <f32>::sse_encode(self.filter_y, serializer);
        <f32>::sse_encode(self.preflash_ev, serializer);
        <f32>::sse_encode(self.print_exposure_ev, serializer);
        <f32>::sse_encode(self.developer_exhaustion, serializer);
        <crate::color_science::spectral_emulsion::profiles::NegativeEmulsionProfile>::sse_encode(
            self.negative_profile,
            serializer,
        );
        <crate::color_science::spectral_emulsion::profiles::PrintPaperProfile>::sse_encode(
            self.print_paper,
            serializer,
        );
        <f32>::sse_encode(self.paper_contrast, serializer);
        <f32>::sse_encode(self.print_glare, serializer);
    }
}

impl SseEncode for crate::color_science::spectral_filter::SpectralFilterShape {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::color_science::spectral_filter::SpectralFilterShape::Bandpass => 0,
                crate::color_science::spectral_filter::SpectralFilterShape::Shortpass => 1,
                crate::color_science::spectral_filter::SpectralFilterShape::Longpass => 2,
                crate::color_science::spectral_filter::SpectralFilterShape::Notch => 3,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::color_science::spectral_filter::SpectralGlassFilter {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::color_science::spectral_filter::SpectralGlassFilter::None => 0,
                crate::color_science::spectral_filter::SpectralGlassFilter::Wratten8Yellow => 1,
                crate::color_science::spectral_filter::SpectralGlassFilter::Wratten21Orange => 2,
                crate::color_science::spectral_filter::SpectralGlassFilter::Wratten25Red => 3,
                crate::color_science::spectral_filter::SpectralGlassFilter::Wratten11Green => 4,
                crate::color_science::spectral_filter::SpectralGlassFilter::Orthochromatic580 => 5,
                crate::color_science::spectral_filter::SpectralGlassFilter::Wratten47Blue => 6,
                crate::color_science::spectral_filter::SpectralGlassFilter::DidymiumSodiumNotch => {
                    7
                }
                crate::color_science::spectral_filter::SpectralGlassFilter::Orthochromatic550 => 8,
                crate::color_science::spectral_filter::SpectralGlassFilter::YellowGreenFoliage => 9,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::recipe::color_curves::SplineControlPoint {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f32>::sse_encode(self.x, serializer);
        <f32>::sse_encode(self.y, serializer);
    }
}

impl SseEncode for crate::recipe::grading_extensions::SpotHealMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::recipe::grading_extensions::SpotHealMode::Heal => 0,
                crate::recipe::grading_extensions::SpotHealMode::Clone => 1,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::color_science::spot_heal::SpotHealOffsetSuggestion {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f32>::sse_encode(self.source_dx, serializer);
        <f32>::sse_encode(self.source_dy, serializer);
        <f32>::sse_encode(self.match_error, serializer);
    }
}

impl SseEncode for crate::recipe::grading_extensions::SpotHealStroke {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f32>::sse_encode(self.start_x, serializer);
        <f32>::sse_encode(self.start_y, serializer);
        <f32>::sse_encode(self.end_x, serializer);
        <f32>::sse_encode(self.end_y, serializer);
        <f32>::sse_encode(self.radius, serializer);
        <f32>::sse_encode(self.feather, serializer);
        <f32>::sse_encode(self.source_dx, serializer);
        <f32>::sse_encode(self.source_dy, serializer);
        <f32>::sse_encode(self.opacity, serializer);
        <crate::recipe::grading_extensions::SpotHealMode>::sse_encode(self.mode, serializer);
    }
}

impl SseEncode for crate::capture::exposure_limits::StabilizedExposureReadout {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <u32>::sse_encode(self.display_iso, serializer);
        <f64>::sse_encode(self.display_shutter_s, serializer);
        <bool>::sse_encode(self.iso_changed, serializer);
        <bool>::sse_encode(self.shutter_changed, serializer);
    }
}

impl SseEncode for crate::capture::qr::thumbnails::StockCatalogThumbnail {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <Option<crate::presets::FilmStockId>>::sse_encode(self.stock_id, serializer);
        <String>::sse_encode(self.key, serializer);
        <Vec<u8>>::sse_encode(self.bmp_bytes, serializer);
    }
}

impl SseEncode for crate::scopes::SyntheticScenePreset {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::scopes::SyntheticScenePreset::ColorCheckerStudio => 0,
                crate::scopes::SyntheticScenePreset::NeonNightStreet => 1,
                crate::scopes::SyntheticScenePreset::GoldenHourPortrait => 2,
                crate::scopes::SyntheticScenePreset::HighContrastArchitecture => 3,
                crate::scopes::SyntheticScenePreset::MonochromeStillLife => 4,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::recipe::grading_extensions::TargetedColorSlice {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f32>::sse_encode(self.target_hue_deg, serializer);
        <f32>::sse_encode(self.target_chroma, serializer);
        <f32>::sse_encode(self.target_lightness, serializer);
        <f32>::sse_encode(self.smoothness_deg, serializer);
        <f32>::sse_encode(self.hue_shift_deg, serializer);
        <f32>::sse_encode(self.saturation_delta, serializer);
        <f32>::sse_encode(self.lightness_delta, serializer);
        <f32>::sse_encode(self.uniformity, serializer);
        <bool>::sse_encode(self.isolate_range_preview, serializer);
    }
}

impl SseEncode for crate::api::ssot_camera::ThinLensDofResult {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f64>::sse_encode(self.near_limit_m, serializer);
        <f64>::sse_encode(self.far_limit_m, serializer);
        <f64>::sse_encode(self.hyperfocal_distance_m, serializer);
        <f64>::sse_encode(self.circle_of_confusion_mm, serializer);
        <bool>::sse_encode(self.is_far_infinite, serializer);
    }
}

impl SseEncode for crate::capture::transform::TiffOrientation {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::capture::transform::TiffOrientation::TopLeft => 0,
                crate::capture::transform::TiffOrientation::TopRight => 1,
                crate::capture::transform::TiffOrientation::BottomRight => 2,
                crate::capture::transform::TiffOrientation::BottomLeft => 3,
                crate::capture::transform::TiffOrientation::LeftTop => 4,
                crate::capture::transform::TiffOrientation::RightTop => 5,
                crate::capture::transform::TiffOrientation::RightBottom => 6,
                crate::capture::transform::TiffOrientation::LeftBottom => 7,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::presets::ToneCurveSamples {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <Vec<f32>>::sse_encode(self.x_axis, serializer);
        <Vec<f32>>::sse_encode(self.master_luma, serializer);
        <Vec<f32>>::sse_encode(self.red, serializer);
        <Vec<f32>>::sse_encode(self.green, serializer);
        <Vec<f32>>::sse_encode(self.blue, serializer);
    }
}

impl SseEncode for crate::recipe::modes::TonemapMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::recipe::modes::TonemapMode::AgX => 0,
                crate::recipe::modes::TonemapMode::Aces => 1,
                crate::recipe::modes::TonemapMode::Reinhard => 2,
                crate::recipe::modes::TonemapMode::Sigmoid => 3,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::capture::af_tracking::TrackedSubjectKind {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::capture::af_tracking::TrackedSubjectKind::None => 0,
                crate::capture::af_tracking::TrackedSubjectKind::Face => 1,
                crate::capture::af_tracking::TrackedSubjectKind::Object => 2,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for u16 {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        serializer.cursor.write_u16::<NativeEndian>(self).unwrap();
    }
}

impl SseEncode for u32 {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        serializer.cursor.write_u32::<NativeEndian>(self).unwrap();
    }
}

impl SseEncode for u64 {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        serializer.cursor.write_u64::<NativeEndian>(self).unwrap();
    }
}

impl SseEncode for u8 {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        serializer.cursor.write_u8(self).unwrap();
    }
}

impl SseEncode for () {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {}
}

impl SseEncode for usize {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        serializer
            .cursor
            .write_u64::<NativeEndian>(self as _)
            .unwrap();
    }
}

impl SseEncode for crate::capture::view_transform::ViewPoint {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f32>::sse_encode(self.x_norm, serializer);
        <f32>::sse_encode(self.y_norm, serializer);
    }
}

impl SseEncode for crate::capture::view_transform::ViewTransform {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f32>::sse_encode(self.viewport_width, serializer);
        <f32>::sse_encode(self.viewport_height, serializer);
        <u32>::sse_encode(self.sensor_width, serializer);
        <u32>::sse_encode(self.sensor_height, serializer);
        <crate::capture::view_transform::PreviewFit>::sse_encode(self.fit, serializer);
        <f32>::sse_encode(self.crop_factor, serializer);
        <crate::capture::finishing::AspectFrame>::sse_encode(self.aspect, serializer);
        <i32>::sse_encode(self.sensor_orientation_degrees, serializer);
        <crate::capture::orientation::LensFacing>::sse_encode(self.lens_facing, serializer);
        <crate::capture::orientation::CaptureOrientation>::sse_encode(
            self.capture_orientation,
            serializer,
        );
        <f32>::sse_encode(self.region_half_size_norm, serializer);
    }
}

impl SseEncode for crate::scopes::WaveformColumn {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <f32>::sse_encode(self.x_norm, serializer);
        <f32>::sse_encode(self.min_ire, serializer);
        <f32>::sse_encode(self.p10_ire, serializer);
        <f32>::sse_encode(self.median_ire, serializer);
        <f32>::sse_encode(self.p90_ire, serializer);
        <f32>::sse_encode(self.max_ire, serializer);
        <f32>::sse_encode(self.mean_r_ire, serializer);
        <f32>::sse_encode(self.mean_g_ire, serializer);
        <f32>::sse_encode(self.mean_b_ire, serializer);
    }
}

impl SseEncode for crate::api::ssot_camera::WebAutoExposureAction {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <i32>::sse_encode(
            match self {
                crate::api::ssot_camera::WebAutoExposureAction::NoChange => 0,
                crate::api::ssot_camera::WebAutoExposureAction::ApplyManual => 1,
                crate::api::ssot_camera::WebAutoExposureAction::ReleaseContinuous => 2,
                _ => {
                    unimplemented!("");
                }
            },
            serializer,
        );
    }
}

impl SseEncode for crate::api::ssot_camera::WebAutoExposureDecision {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <crate::api::ssot_camera::WebAutoExposureAction>::sse_encode(self.action, serializer);
        <bool>::sse_encode(self.next_bounded_active, serializer);
        <u64>::sse_encode(self.unclamped_metered_exposure_ns, serializer);
        <u32>::sse_encode(self.unclamped_metered_iso, serializer);
        <u64>::sse_encode(self.target_exposure_ns, serializer);
        <u32>::sse_encode(self.target_iso, serializer);
        <f64>::sse_encode(self.next_reference_converged_luma_y, serializer);
        <bool>::sse_encode(self.can_release_to_continuous, serializer);
    }
}

impl SseEncode for crate::api::ssot_camera::WebAutoExposureInput {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_encode(self, serializer: &mut flutter_rust_bridge::for_generated::SseSerializer) {
        <crate::capture::exposure_limits::AutoExposureLimits>::sse_encode(self.limits, serializer);
        <f64>::sse_encode(self.effective_focal_length_mm, serializer);
        <u64>::sse_encode(self.sensor_min_exposure_ns, serializer);
        <u64>::sse_encode(self.sensor_max_exposure_ns, serializer);
        <u32>::sse_encode(self.sensor_min_iso, serializer);
        <u32>::sse_encode(self.sensor_max_iso, serializer);
        <bool>::sse_encode(self.bounded_active, serializer);
        <u64>::sse_encode(self.metered_exposure_ns, serializer);
        <u32>::sse_encode(self.metered_iso, serializer);
        <u64>::sse_encode(self.applied_clamped_exposure_ns, serializer);
        <u32>::sse_encode(self.applied_clamped_iso, serializer);
        <f64>::sse_encode(self.reference_converged_luma_y, serializer);
        <Option<f64>>::sse_encode(self.measured_luma_y, serializer);
        <f64>::sse_encode(self.hysteresis_ratio, serializer);
    }
}

#[cfg(not(target_family = "wasm"))]
mod io {
    // This file is automatically generated, so please do not edit it.
    // @generated by `flutter_rust_bridge`@ 2.13.0.

    // Section: imports

    use flutter_rust_bridge::{
        Handler, IntoIntoDart,
        for_generated::{
            Lifetimeable, Lockable,
            byteorder::{NativeEndian, ReadBytesExt, WriteBytesExt},
            transform_result_dco,
        },
    };

    use super::*;

    // Section: boilerplate

    flutter_rust_bridge::frb_generated_boilerplate_io!();
}
#[cfg(not(target_family = "wasm"))]
pub use io::*;

/// cbindgen:ignore
#[cfg(target_family = "wasm")]
mod web {
    // This file is automatically generated, so please do not edit it.
    // @generated by `flutter_rust_bridge`@ 2.13.0.

    // Section: imports

    use flutter_rust_bridge::{
        Handler, IntoIntoDart,
        for_generated::{
            Lifetimeable, Lockable,
            byteorder::{NativeEndian, ReadBytesExt, WriteBytesExt},
            transform_result_dco, wasm_bindgen,
            wasm_bindgen::prelude::*,
        },
    };

    use super::*;

    // Section: boilerplate

    flutter_rust_bridge::frb_generated_boilerplate_web!();
}
#[cfg(target_family = "wasm")]
pub use web::*;
