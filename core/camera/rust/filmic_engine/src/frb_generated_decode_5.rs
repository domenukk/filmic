use super::*;

impl SseDecode for crate::capture::lens::PhysicalCamera {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_cameraId = <String>::sse_decode(deserializer);
        let mut var_focalLengthMm = <f32>::sse_decode(deserializer);
        let mut var_sensorWidthMm = <f32>::sse_decode(deserializer);
        let mut var_sensorHeightMm = <f32>::sse_decode(deserializer);
        let mut var_pixelWidth = <u32>::sse_decode(deserializer);
        let mut var_pixelHeight = <u32>::sse_decode(deserializer);
        return crate::capture::lens::PhysicalCamera {
            camera_id: var_cameraId,
            focal_length_mm: var_focalLengthMm,
            sensor_width_mm: var_sensorWidthMm,
            sensor_height_mm: var_sensorHeightMm,
            pixel_width: var_pixelWidth,
            pixel_height: var_pixelHeight,
        };
    }
}

impl SseDecode for crate::capture::transform::PixelRect {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_x = <u32>::sse_decode(deserializer);
        let mut var_y = <u32>::sse_decode(deserializer);
        let mut var_width = <u32>::sse_decode(deserializer);
        let mut var_height = <u32>::sse_decode(deserializer);
        return crate::capture::transform::PixelRect {
            x: var_x,
            y: var_y,
            width: var_width,
            height: var_height,
        };
    }
}

impl SseDecode for crate::capture::transform::PixelSize {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_width = <u32>::sse_decode(deserializer);
        let mut var_height = <u32>::sse_decode(deserializer);
        return crate::capture::transform::PixelSize {
            width: var_width,
            height: var_height,
        };
    }
}

impl SseDecode for crate::capture::finishing::PreviewExposureMatch {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_targetMeanLumaIre = <f32>::sse_decode(deserializer);
        let mut var_previewRecipeOffsetEv = <f32>::sse_decode(deserializer);
        let mut var_targetLumaStdIre = <Option<f32>>::sse_decode(deserializer);
        return crate::capture::finishing::PreviewExposureMatch {
            target_mean_luma_ire: var_targetMeanLumaIre,
            preview_recipe_offset_ev: var_previewRecipeOffsetEv,
            target_luma_std_ire: var_targetLumaStdIre,
        };
    }
}

impl SseDecode for crate::capture::view_transform::PreviewFit {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::capture::view_transform::PreviewFit::Cover,
            1 => crate::capture::view_transform::PreviewFit::Contain,
            _ => unreachable!("Invalid variant for PreviewFit: {}", inner),
        };
    }
}

impl SseDecode for crate::color_science::spectral_emulsion::profiles::PrintPaperProfile {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::color_science::spectral_emulsion::profiles::PrintPaperProfile::StandardPrint,
1 => crate::color_science::spectral_emulsion::profiles::PrintPaperProfile::PortraitSoftPrint,
2 => crate::color_science::spectral_emulsion::profiles::PrintPaperProfile::DisplayGlossPrint,
3 => crate::color_science::spectral_emulsion::profiles::PrintPaperProfile::WarmFiberPrint,
4 => crate::color_science::spectral_emulsion::profiles::PrintPaperProfile::DirectNegativeScan,
            _ => unreachable!("Invalid variant for PrintPaperProfile: {}", inner),
        };
    }
}

impl SseDecode for crate::roll_character::PushPull {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::roll_character::PushPull::Pull1,
            1 => crate::roll_character::PushPull::BoxSpeed,
            2 => crate::roll_character::PushPull::Push1,
            3 => crate::roll_character::PushPull::Push2,
            _ => unreachable!("Invalid variant for PushPull: {}", inner),
        };
    }
}

impl SseDecode for crate::capture::qr::QrMatrix {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_width = <u32>::sse_decode(deserializer);
        let mut var_modules = <Vec<u8>>::sse_decode(deserializer);
        return crate::capture::qr::QrMatrix {
            width: var_width,
            modules: var_modules,
        };
    }
}

impl SseDecode for crate::capture::qr::QrPayloadKind {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::capture::qr::QrPayloadKind::FilmicRecipe,
            1 => crate::capture::qr::QrPayloadKind::WebUrl,
            2 => crate::capture::qr::QrPayloadKind::Mailto,
            3 => crate::capture::qr::QrPayloadKind::Tel,
            4 => crate::capture::qr::QrPayloadKind::PlainText,
            _ => unreachable!("Invalid variant for QrPayloadKind: {}", inner),
        };
    }
}

impl SseDecode for crate::capture::qr::QrScanDetection {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_payload = <String>::sse_decode(deserializer);
        let mut var_kind = <crate::capture::qr::QrPayloadKind>::sse_decode(deserializer);
        let mut var_displayLabel = <String>::sse_decode(deserializer);
        let mut var_subtitle = <String>::sse_decode(deserializer);
        let mut var_recipeJson = <Option<String>>::sse_decode(deserializer);
        let mut var_boundsNorm = <[f32; 4]>::sse_decode(deserializer);
        return crate::capture::qr::QrScanDetection {
            payload: var_payload,
            kind: var_kind,
            display_label: var_displayLabel,
            subtitle: var_subtitle,
            recipe_json: var_recipeJson,
            bounds_norm: var_boundsNorm,
        };
    }
}

impl SseDecode for crate::scopes::RangefinderPatchState {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_offsetNorm = <f32>::sse_decode(deserializer);
        let mut var_currentSharpness = <f32>::sse_decode(deserializer);
        let mut var_peakSharpness = <f32>::sse_decode(deserializer);
        let mut var_aligned = <bool>::sse_decode(deserializer);
        return crate::scopes::RangefinderPatchState {
            offset_norm: var_offsetNorm,
            current_sharpness: var_currentSharpness,
            peak_sharpness: var_peakSharpness,
            aligned: var_aligned,
        };
    }
}

impl SseDecode for crate::api::RawMetadataInfo {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_make = <String>::sse_decode(deserializer);
        let mut var_model = <String>::sse_decode(deserializer);
        let mut var_width = <u32>::sse_decode(deserializer);
        let mut var_height = <u32>::sse_decode(deserializer);
        let mut var_cfaPattern = <String>::sse_decode(deserializer);
        let mut var_wbCoeffs = <Vec<f32>>::sse_decode(deserializer);
        let mut var_blackLevels = <Vec<u16>>::sse_decode(deserializer);
        let mut var_whiteLevels = <Vec<u16>>::sse_decode(deserializer);
        return crate::api::RawMetadataInfo {
            make: var_make,
            model: var_model,
            width: var_width,
            height: var_height,
            cfa_pattern: var_cfaPattern,
            wb_coeffs: var_wbCoeffs,
            black_levels: var_blackLevels,
            white_levels: var_whiteLevels,
        };
    }
}

impl SseDecode for crate::recipe::edit_document::selective_merge::RecipeCopyCategory {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::recipe::edit_document::selective_merge::RecipeCopyCategory::FilmStockAndColor,
1 => crate::recipe::edit_document::selective_merge::RecipeCopyCategory::FiltersAndEffects,
2 => crate::recipe::edit_document::selective_merge::RecipeCopyCategory::ExposureAndWb,
3 => crate::recipe::edit_document::selective_merge::RecipeCopyCategory::DenoiseAndSharpening,
4 => crate::recipe::edit_document::selective_merge::RecipeCopyCategory::PointColor,
5 => crate::recipe::edit_document::selective_merge::RecipeCopyCategory::GeometryAndCrop,
6 => crate::recipe::edit_document::selective_merge::RecipeCopyCategory::LocalMasks,
7 => crate::recipe::edit_document::selective_merge::RecipeCopyCategory::SpotHeals,
            _ => unreachable!("Invalid variant for RecipeCopyCategory: {}", inner),
        };
    }
}

impl SseDecode for crate::recipe::modes::RecipeInputDomain {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::recipe::modes::RecipeInputDomain::Rgb,
            1 => crate::recipe::modes::RecipeInputDomain::Raw,
            _ => unreachable!("Invalid variant for RecipeInputDomain: {}", inner),
        };
    }
}

impl SseDecode for crate::capture::qr::card::RecipeQrCardStyle {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::capture::qr::card::RecipeQrCardStyle::Obsidian,
            1 => crate::capture::qr::card::RecipeQrCardStyle::GalleryWhite,
            _ => unreachable!("Invalid variant for RecipeQrCardStyle: {}", inner),
        };
    }
}

impl SseDecode for (u32, u32) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_field0 = <u32>::sse_decode(deserializer);
        let mut var_field1 = <u32>::sse_decode(deserializer);
        return (var_field0, var_field1);
    }
}

impl SseDecode for crate::roll_character::RollCharacter {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_batchSeed = <u64>::sse_decode(deserializer);
        let mut var_expiry = <crate::roll_character::FilmExpiry>::sse_decode(deserializer);
        let mut var_pushPull = <crate::roll_character::PushPull>::sse_decode(deserializer);
        let mut var_authenticLeader = <bool>::sse_decode(deserializer);
        return crate::roll_character::RollCharacter {
            batch_seed: var_batchSeed,
            expiry: var_expiry,
            push_pull: var_pushPull,
            authentic_leader: var_authenticLeader,
        };
    }
}

impl SseDecode for crate::color_science::advanced_color::SampledPhotoColor {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_srgbR = <u8>::sse_decode(deserializer);
        let mut var_srgbG = <u8>::sse_decode(deserializer);
        let mut var_srgbB = <u8>::sse_decode(deserializer);
        let mut var_hex = <String>::sse_decode(deserializer);
        let mut var_oklchL = <f32>::sse_decode(deserializer);
        let mut var_oklchC = <f32>::sse_decode(deserializer);
        let mut var_oklchHDeg = <f32>::sse_decode(deserializer);
        let mut var_suggestedTemperatureK = <f32>::sse_decode(deserializer);
        let mut var_suggestedTint = <f32>::sse_decode(deserializer);
        return crate::color_science::advanced_color::SampledPhotoColor {
            srgb_r: var_srgbR,
            srgb_g: var_srgbG,
            srgb_b: var_srgbB,
            hex: var_hex,
            oklch_l: var_oklchL,
            oklch_c: var_oklchC,
            oklch_h_deg: var_oklchHDeg,
            suggested_temperature_k: var_suggestedTemperatureK,
            suggested_tint: var_suggestedTint,
        };
    }
}

impl SseDecode for crate::capture::exposure_limits::SensorExposureCapabilities {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_minShutterS = <f64>::sse_decode(deserializer);
        let mut var_maxShutterS = <f64>::sse_decode(deserializer);
        let mut var_minIso = <u32>::sse_decode(deserializer);
        let mut var_maxIso = <u32>::sse_decode(deserializer);
        return crate::capture::exposure_limits::SensorExposureCapabilities {
            min_shutter_s: var_minShutterS,
            max_shutter_s: var_maxShutterS,
            min_iso: var_minIso,
            max_iso: var_maxIso,
        };
    }
}

impl SseDecode for crate::recipe::modes::SensorLogMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::recipe::modes::SensorLogMode::LinearScene,
            1 => crate::recipe::modes::SensorLogMode::FilmicLog2,
            2 => crate::recipe::modes::SensorLogMode::AcesCct,
            _ => unreachable!("Invalid variant for SensorLogMode: {}", inner),
        };
    }
}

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

impl SseDecode for crate::color_science::solarization::SolarizationMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::color_science::solarization::SolarizationMode::None,
            1 => crate::color_science::solarization::SolarizationMode::Subtle,
            2 => crate::color_science::solarization::SolarizationMode::Dramatic,
            _ => unreachable!("Invalid variant for SolarizationMode: {}", inner),
        };
    }
}

impl SseDecode for crate::color_science::spectral_filter::SpectralCustomFilter {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_shape =
            <crate::color_science::spectral_filter::SpectralFilterShape>::sse_decode(deserializer);
        let mut var_loNm = <f32>::sse_decode(deserializer);
        let mut var_hiNm = <f32>::sse_decode(deserializer);
        let mut var_loRollNm = <f32>::sse_decode(deserializer);
        let mut var_hiRollNm = <f32>::sse_decode(deserializer);
        let mut var_floor = <f32>::sse_decode(deserializer);
        let mut var_strength = <f32>::sse_decode(deserializer);
        let mut var_compensateExposure = <bool>::sse_decode(deserializer);
        return crate::color_science::spectral_filter::SpectralCustomFilter {
            shape: var_shape,
            lo_nm: var_loNm,
            hi_nm: var_hiNm,
            lo_roll_nm: var_loRollNm,
            hi_roll_nm: var_hiRollNm,
            floor: var_floor,
            strength: var_strength,
            compensate_exposure: var_compensateExposure,
        };
    }
}

impl SseDecode for crate::color_science::spectral_emulsion::SpectralEmulsionMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::color_science::spectral_emulsion::SpectralEmulsionMode::Standard,
1 => crate::color_science::spectral_emulsion::SpectralEmulsionMode::AnalyticalPrintCascade,
2 => crate::color_science::spectral_emulsion::SpectralEmulsionMode::Spectral41BandCascade,
            _ => unreachable!("Invalid variant for SpectralEmulsionMode: {}", inner),
        };
    }
}

impl SseDecode for crate::color_science::spectral_emulsion::SpectralEnlargerConfig {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_filterC = <f32>::sse_decode(deserializer);
        let mut var_filterM = <f32>::sse_decode(deserializer);
        let mut var_filterY = <f32>::sse_decode(deserializer);
        let mut var_preflashEv = <f32>::sse_decode(deserializer);
        let mut var_printExposureEv = <f32>::sse_decode(deserializer);
        let mut var_developerExhaustion = <f32>::sse_decode(deserializer);
        let mut var_negativeProfile = <crate::color_science::spectral_emulsion::profiles::NegativeEmulsionProfile>::sse_decode(deserializer);
        let mut var_printPaper =
            <crate::color_science::spectral_emulsion::profiles::PrintPaperProfile>::sse_decode(
                deserializer,
            );
        let mut var_paperContrast = <f32>::sse_decode(deserializer);
        let mut var_printGlare = <f32>::sse_decode(deserializer);
        return crate::color_science::spectral_emulsion::SpectralEnlargerConfig {
            filter_c: var_filterC,
            filter_m: var_filterM,
            filter_y: var_filterY,
            preflash_ev: var_preflashEv,
            print_exposure_ev: var_printExposureEv,
            developer_exhaustion: var_developerExhaustion,
            negative_profile: var_negativeProfile,
            print_paper: var_printPaper,
            paper_contrast: var_paperContrast,
            print_glare: var_printGlare,
        };
    }
}

impl SseDecode for crate::color_science::spectral_filter::SpectralFilterShape {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::color_science::spectral_filter::SpectralFilterShape::Bandpass,
            1 => crate::color_science::spectral_filter::SpectralFilterShape::Shortpass,
            2 => crate::color_science::spectral_filter::SpectralFilterShape::Longpass,
            3 => crate::color_science::spectral_filter::SpectralFilterShape::Notch,
            _ => unreachable!("Invalid variant for SpectralFilterShape: {}", inner),
        };
    }
}

impl SseDecode for crate::color_science::spectral_filter::SpectralGlassFilter {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::color_science::spectral_filter::SpectralGlassFilter::None,
            1 => crate::color_science::spectral_filter::SpectralGlassFilter::Wratten8Yellow,
            2 => crate::color_science::spectral_filter::SpectralGlassFilter::Wratten21Orange,
            3 => crate::color_science::spectral_filter::SpectralGlassFilter::Wratten25Red,
            4 => crate::color_science::spectral_filter::SpectralGlassFilter::Wratten11Green,
            5 => crate::color_science::spectral_filter::SpectralGlassFilter::Orthochromatic580,
            6 => crate::color_science::spectral_filter::SpectralGlassFilter::Wratten47Blue,
            7 => crate::color_science::spectral_filter::SpectralGlassFilter::DidymiumSodiumNotch,
            8 => crate::color_science::spectral_filter::SpectralGlassFilter::Orthochromatic550,
            9 => crate::color_science::spectral_filter::SpectralGlassFilter::YellowGreenFoliage,
            _ => unreachable!("Invalid variant for SpectralGlassFilter: {}", inner),
        };
    }
}

impl SseDecode for crate::recipe::color_curves::SplineControlPoint {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_x = <f32>::sse_decode(deserializer);
        let mut var_y = <f32>::sse_decode(deserializer);
        return crate::recipe::color_curves::SplineControlPoint { x: var_x, y: var_y };
    }
}

impl SseDecode for crate::recipe::grading_extensions::SpotHealMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::recipe::grading_extensions::SpotHealMode::Heal,
            1 => crate::recipe::grading_extensions::SpotHealMode::Clone,
            _ => unreachable!("Invalid variant for SpotHealMode: {}", inner),
        };
    }
}

impl SseDecode for crate::color_science::spot_heal::SpotHealOffsetSuggestion {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_sourceDx = <f32>::sse_decode(deserializer);
        let mut var_sourceDy = <f32>::sse_decode(deserializer);
        let mut var_matchError = <f32>::sse_decode(deserializer);
        return crate::color_science::spot_heal::SpotHealOffsetSuggestion {
            source_dx: var_sourceDx,
            source_dy: var_sourceDy,
            match_error: var_matchError,
        };
    }
}

impl SseDecode for crate::recipe::grading_extensions::SpotHealStroke {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_startX = <f32>::sse_decode(deserializer);
        let mut var_startY = <f32>::sse_decode(deserializer);
        let mut var_endX = <f32>::sse_decode(deserializer);
        let mut var_endY = <f32>::sse_decode(deserializer);
        let mut var_radius = <f32>::sse_decode(deserializer);
        let mut var_feather = <f32>::sse_decode(deserializer);
        let mut var_sourceDx = <f32>::sse_decode(deserializer);
        let mut var_sourceDy = <f32>::sse_decode(deserializer);
        let mut var_opacity = <f32>::sse_decode(deserializer);
        let mut var_mode =
            <crate::recipe::grading_extensions::SpotHealMode>::sse_decode(deserializer);
        return crate::recipe::grading_extensions::SpotHealStroke {
            start_x: var_startX,
            start_y: var_startY,
            end_x: var_endX,
            end_y: var_endY,
            radius: var_radius,
            feather: var_feather,
            source_dx: var_sourceDx,
            source_dy: var_sourceDy,
            opacity: var_opacity,
            mode: var_mode,
        };
    }
}

impl SseDecode for crate::capture::exposure_limits::StabilizedExposureReadout {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_displayIso = <u32>::sse_decode(deserializer);
        let mut var_displayShutterS = <f64>::sse_decode(deserializer);
        let mut var_isoChanged = <bool>::sse_decode(deserializer);
        let mut var_shutterChanged = <bool>::sse_decode(deserializer);
        return crate::capture::exposure_limits::StabilizedExposureReadout {
            display_iso: var_displayIso,
            display_shutter_s: var_displayShutterS,
            iso_changed: var_isoChanged,
            shutter_changed: var_shutterChanged,
        };
    }
}

impl SseDecode for crate::capture::qr::thumbnails::StockCatalogThumbnail {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_stockId = <Option<crate::presets::FilmStockId>>::sse_decode(deserializer);
        let mut var_key = <String>::sse_decode(deserializer);
        let mut var_bmpBytes = <Vec<u8>>::sse_decode(deserializer);
        return crate::capture::qr::thumbnails::StockCatalogThumbnail {
            stock_id: var_stockId,
            key: var_key,
            bmp_bytes: var_bmpBytes,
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

impl SseDecode for crate::recipe::grading_extensions::TargetedColorSlice {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_targetHueDeg = <f32>::sse_decode(deserializer);
        let mut var_targetChroma = <f32>::sse_decode(deserializer);
        let mut var_targetLightness = <f32>::sse_decode(deserializer);
        let mut var_smoothnessDeg = <f32>::sse_decode(deserializer);
        let mut var_hueShiftDeg = <f32>::sse_decode(deserializer);
        let mut var_saturationDelta = <f32>::sse_decode(deserializer);
        let mut var_lightnessDelta = <f32>::sse_decode(deserializer);
        let mut var_uniformity = <f32>::sse_decode(deserializer);
        let mut var_isolateRangePreview = <bool>::sse_decode(deserializer);
        return crate::recipe::grading_extensions::TargetedColorSlice {
            target_hue_deg: var_targetHueDeg,
            target_chroma: var_targetChroma,
            target_lightness: var_targetLightness,
            smoothness_deg: var_smoothnessDeg,
            hue_shift_deg: var_hueShiftDeg,
            saturation_delta: var_saturationDelta,
            lightness_delta: var_lightnessDelta,
            uniformity: var_uniformity,
            isolate_range_preview: var_isolateRangePreview,
        };
    }
}

impl SseDecode for crate::api::ssot_camera::ThinLensDofResult {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_nearLimitM = <f64>::sse_decode(deserializer);
        let mut var_farLimitM = <f64>::sse_decode(deserializer);
        let mut var_hyperfocalDistanceM = <f64>::sse_decode(deserializer);
        let mut var_circleOfConfusionMm = <f64>::sse_decode(deserializer);
        let mut var_isFarInfinite = <bool>::sse_decode(deserializer);
        return crate::api::ssot_camera::ThinLensDofResult {
            near_limit_m: var_nearLimitM,
            far_limit_m: var_farLimitM,
            hyperfocal_distance_m: var_hyperfocalDistanceM,
            circle_of_confusion_mm: var_circleOfConfusionMm,
            is_far_infinite: var_isFarInfinite,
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

impl SseDecode for crate::recipe::modes::TonemapMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::recipe::modes::TonemapMode::AgX,
            1 => crate::recipe::modes::TonemapMode::Aces,
            2 => crate::recipe::modes::TonemapMode::Reinhard,
            3 => crate::recipe::modes::TonemapMode::Sigmoid,
            _ => unreachable!("Invalid variant for TonemapMode: {}", inner),
        };
    }
}

impl SseDecode for crate::capture::af_tracking::TrackedSubjectKind {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::capture::af_tracking::TrackedSubjectKind::None,
            1 => crate::capture::af_tracking::TrackedSubjectKind::Face,
            2 => crate::capture::af_tracking::TrackedSubjectKind::Object,
            _ => unreachable!("Invalid variant for TrackedSubjectKind: {}", inner),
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

impl SseDecode for usize {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        deserializer.cursor.read_u64::<NativeEndian>().unwrap() as _
    }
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

impl SseDecode for crate::api::ssot_camera::WebAutoExposureAction {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::api::ssot_camera::WebAutoExposureAction::NoChange,
            1 => crate::api::ssot_camera::WebAutoExposureAction::ApplyManual,
            2 => crate::api::ssot_camera::WebAutoExposureAction::ReleaseContinuous,
            _ => unreachable!("Invalid variant for WebAutoExposureAction: {}", inner),
        };
    }
}

impl SseDecode for crate::api::ssot_camera::WebAutoExposureDecision {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_action =
            <crate::api::ssot_camera::WebAutoExposureAction>::sse_decode(deserializer);
        let mut var_nextBoundedActive = <bool>::sse_decode(deserializer);
        let mut var_unclampedMeteredExposureNs = <u64>::sse_decode(deserializer);
        let mut var_unclampedMeteredIso = <u32>::sse_decode(deserializer);
        let mut var_targetExposureNs = <u64>::sse_decode(deserializer);
        let mut var_targetIso = <u32>::sse_decode(deserializer);
        let mut var_nextReferenceConvergedLumaY = <f64>::sse_decode(deserializer);
        let mut var_canReleaseToContinuous = <bool>::sse_decode(deserializer);
        return crate::api::ssot_camera::WebAutoExposureDecision {
            action: var_action,
            next_bounded_active: var_nextBoundedActive,
            unclamped_metered_exposure_ns: var_unclampedMeteredExposureNs,
            unclamped_metered_iso: var_unclampedMeteredIso,
            target_exposure_ns: var_targetExposureNs,
            target_iso: var_targetIso,
            next_reference_converged_luma_y: var_nextReferenceConvergedLumaY,
            can_release_to_continuous: var_canReleaseToContinuous,
        };
    }
}

impl SseDecode for crate::api::ssot_camera::WebAutoExposureInput {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_limits =
            <crate::capture::exposure_limits::AutoExposureLimits>::sse_decode(deserializer);
        let mut var_effectiveFocalLengthMm = <f64>::sse_decode(deserializer);
        let mut var_sensorMinExposureNs = <u64>::sse_decode(deserializer);
        let mut var_sensorMaxExposureNs = <u64>::sse_decode(deserializer);
        let mut var_sensorMinIso = <u32>::sse_decode(deserializer);
        let mut var_sensorMaxIso = <u32>::sse_decode(deserializer);
        let mut var_boundedActive = <bool>::sse_decode(deserializer);
        let mut var_meteredExposureNs = <u64>::sse_decode(deserializer);
        let mut var_meteredIso = <u32>::sse_decode(deserializer);
        let mut var_appliedClampedExposureNs = <u64>::sse_decode(deserializer);
        let mut var_appliedClampedIso = <u32>::sse_decode(deserializer);
        let mut var_referenceConvergedLumaY = <f64>::sse_decode(deserializer);
        let mut var_measuredLumaY = <Option<f64>>::sse_decode(deserializer);
        let mut var_hysteresisRatio = <f64>::sse_decode(deserializer);
        return crate::api::ssot_camera::WebAutoExposureInput {
            limits: var_limits,
            effective_focal_length_mm: var_effectiveFocalLengthMm,
            sensor_min_exposure_ns: var_sensorMinExposureNs,
            sensor_max_exposure_ns: var_sensorMaxExposureNs,
            sensor_min_iso: var_sensorMinIso,
            sensor_max_iso: var_sensorMaxIso,
            bounded_active: var_boundedActive,
            metered_exposure_ns: var_meteredExposureNs,
            metered_iso: var_meteredIso,
            applied_clamped_exposure_ns: var_appliedClampedExposureNs,
            applied_clamped_iso: var_appliedClampedIso,
            reference_converged_luma_y: var_referenceConvergedLumaY,
            measured_luma_y: var_measuredLumaY,
            hysteresis_ratio: var_hysteresisRatio,
        };
    }
}

pub(crate) fn pde_ffi_dispatcher_primary_impl(
    func_id: i32,
    port: flutter_rust_bridge::for_generated::MessagePort,
    ptr: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len: i32,
    data_len: i32,
) {
    // Codec=Pde (Serialization + dispatch), see doc to use other codecs
    match func_id {
        24 => wire__crate__api__capture__compress_dng_archival_lossless_impl(
            port,
            ptr,
            rust_vec_len,
            data_len,
        ),
        46 => wire__crate__api__grading_tools__detect_sensor_dust_spots_impl(
            port,
            ptr,
            rust_vec_len,
            data_len,
        ),
        49 => {
            wire__crate__api__capture__develop_capture_file_impl(port, ptr, rust_vec_len, data_len)
        }
        50 => wire__crate__api__capture__develop_capture_file_with_delivery_impl(
            port,
            ptr,
            rust_vec_len,
            data_len,
        ),
        66 => wire__crate__api__grading_tools__estimate_auto_horizon_and_keystone_impl(
            port,
            ptr,
            rust_vec_len,
            data_len,
        ),
        78 => wire__crate__api__grading_tools__extract_look_from_reference_photo_impl(
            port,
            ptr,
            rust_vec_len,
            data_len,
        ),
        82 => wire__crate__api__grading_tools__fit_cube_lut_from_before_after_photos_impl(
            port,
            ptr,
            rust_vec_len,
            data_len,
        ),
        101 => wire__crate__api__capture__merge_and_develop_burst_dng_files_with_delivery_impl(
            port,
            ptr,
            rust_vec_len,
            data_len,
        ),
        137 => wire__crate__api__ssot_recipe__edit_doc_api__run_photo_auto_solve_impl(
            port,
            ptr,
            rust_vec_len,
            data_len,
        ),
        138 => wire__crate__api__ssot_recipe__edit_doc_api__run_video_clip_auto_solve_impl(
            port,
            ptr,
            rust_vec_len,
            data_len,
        ),
        159 => wire__crate__api__capture__metadata_edit__stage_scrubbed_video_file_for_share_impl(
            port,
            ptr,
            rust_vec_len,
            data_len,
        ),
        _ => unreachable!(),
    }
}
