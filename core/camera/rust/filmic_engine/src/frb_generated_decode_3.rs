use super::*;

impl SseDecode for crate::api::ssot_recipe::edit_doc_api::FrbPrintFrameVisibility {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_showFilmSimulation = <bool>::sse_decode(deserializer);
        let mut var_showExposureMetadata = <bool>::sse_decode(deserializer);
        let mut var_showCaptionLabel = <bool>::sse_decode(deserializer);
        return crate::api::ssot_recipe::edit_doc_api::FrbPrintFrameVisibility {
            show_film_simulation: var_showFilmSimulation,
            show_exposure_metadata: var_showExposureMetadata,
            show_caption_label: var_showCaptionLabel,
        };
    }
}

impl SseDecode for crate::api::ssot_recipe::edit_doc_api::FrbRecipeModifier {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_id = <u64>::sse_decode(deserializer);
        let mut var_enabled = <bool>::sse_decode(deserializer);
        let mut var_strength = <f32>::sse_decode(deserializer);
        let mut var_blendMode =
            <crate::recipe::edit_document::modifiers::ModifierBlendMode>::sse_decode(deserializer);
        let mut var_kind =
            <crate::recipe::edit_document::modifiers::ModifierKind>::sse_decode(deserializer);
        let mut var_stageScope =
            <crate::recipe::edit_document::modifiers::ModifierStageScope>::sse_decode(deserializer);
        let mut var_mediaSupport =
            <crate::recipe::edit_document::modifiers::ModifierMediaSupport>::sse_decode(
                deserializer,
            );
        let mut var_supportsStripToZero = <bool>::sse_decode(deserializer);
        let mut var_allowedWhileRollLocked = <bool>::sse_decode(deserializer);
        let mut var_grainGauge = <crate::presets::FilmFormatGauge>::sse_decode(deserializer);
        let mut var_grainRoughness = <f32>::sse_decode(deserializer);
        let mut var_grainColorCorrelation = <f32>::sse_decode(deserializer);
        let mut var_halationBounces = <u32>::sse_decode(deserializer);
        let mut var_halationResponseMode =
            <crate::recipe::optics_and_emulsion::HalationResponseMode>::sse_decode(deserializer);
        let mut var_mistProfile =
            <crate::color_science::diffusion_psf::OpticalMistProfile>::sse_decode(deserializer);
        let mut var_mistScale = <f32>::sse_decode(deserializer);
        let mut var_mistWarmth = <f32>::sse_decode(deserializer);
        let mut var_spectralGlassFilter =
            <crate::color_science::spectral_filter::SpectralGlassFilter>::sse_decode(deserializer);
        let mut var_monoContrastFilter =
            <crate::recipe::MonoContrastFilter>::sse_decode(deserializer);
        let mut var_infraredMode =
            <crate::color_science::infrared::InfraredMode>::sse_decode(deserializer);
        let mut var_flareAnamorphicStreak = <f32>::sse_decode(deserializer);
        let mut var_flareStreakTint =
            <crate::optics::types::AnamorphicCoating>::sse_decode(deserializer);
        let mut var_flareGhostIntensity = <f32>::sse_decode(deserializer);
        let mut var_flareSpectralDispersion = <f32>::sse_decode(deserializer);
        let mut var_flareApertureBlades =
            <crate::optics::types::ApertureBladeCount>::sse_decode(deserializer);
        let mut var_denoiseLuma = <f32>::sse_decode(deserializer);
        let mut var_denoiseChroma = <f32>::sse_decode(deserializer);
        let mut var_pushPullStops = <f32>::sse_decode(deserializer);
        let mut var_crossProcessMode =
            <crate::color_science::cross_processing::CrossProcessMode>::sse_decode(deserializer);
        let mut var_bleachBypassMode =
            <crate::color_science::bleach_bypass::BleachBypassMode>::sse_decode(deserializer);
        let mut var_paperToner =
            <crate::color_science::toning::DarkroomToner>::sse_decode(deserializer);
        let mut var_paperTonerBalance = <f32>::sse_decode(deserializer);
        let mut var_solarizationMode =
            <crate::color_science::solarization::SolarizationMode>::sse_decode(deserializer);
        let mut var_solarizationThreshold = <f32>::sse_decode(deserializer);
        let mut var_customLutTitle = <String>::sse_decode(deserializer);
        let mut var_customLutPath = <Option<String>>::sse_decode(deserializer);
        let mut var_printFrameStyle =
            <crate::capture::photo_frame::PhotoFrameStyle>::sse_decode(deserializer);
        let mut var_printFrameVisibility =
            <crate::api::ssot_recipe::edit_doc_api::FrbPrintFrameVisibility>::sse_decode(
                deserializer,
            );
        let mut var_printFrameCaptionLabel = <String>::sse_decode(deserializer);
        return crate::api::ssot_recipe::edit_doc_api::FrbRecipeModifier {
            id: var_id,
            enabled: var_enabled,
            strength: var_strength,
            blend_mode: var_blendMode,
            kind: var_kind,
            stage_scope: var_stageScope,
            media_support: var_mediaSupport,
            supports_strip_to_zero: var_supportsStripToZero,
            allowed_while_roll_locked: var_allowedWhileRollLocked,
            grain_gauge: var_grainGauge,
            grain_roughness: var_grainRoughness,
            grain_color_correlation: var_grainColorCorrelation,
            halation_bounces: var_halationBounces,
            halation_response_mode: var_halationResponseMode,
            mist_profile: var_mistProfile,
            mist_scale: var_mistScale,
            mist_warmth: var_mistWarmth,
            spectral_glass_filter: var_spectralGlassFilter,
            mono_contrast_filter: var_monoContrastFilter,
            infrared_mode: var_infraredMode,
            flare_anamorphic_streak: var_flareAnamorphicStreak,
            flare_streak_tint: var_flareStreakTint,
            flare_ghost_intensity: var_flareGhostIntensity,
            flare_spectral_dispersion: var_flareSpectralDispersion,
            flare_aperture_blades: var_flareApertureBlades,
            denoise_luma: var_denoiseLuma,
            denoise_chroma: var_denoiseChroma,
            push_pull_stops: var_pushPullStops,
            cross_process_mode: var_crossProcessMode,
            bleach_bypass_mode: var_bleachBypassMode,
            paper_toner: var_paperToner,
            paper_toner_balance: var_paperTonerBalance,
            solarization_mode: var_solarizationMode,
            solarization_threshold: var_solarizationThreshold,
            custom_lut_title: var_customLutTitle,
            custom_lut_path: var_customLutPath,
            print_frame_style: var_printFrameStyle,
            print_frame_visibility: var_printFrameVisibility,
            print_frame_caption_label: var_printFrameCaptionLabel,
        };
    }
}

impl SseDecode for crate::api::ssot_recipe::edit_doc_api::FrbSavedFilterStackDocument {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_format =
            <crate::recipe::edit_document::modifiers::FilmicDocumentFormat>::sse_decode(
                deserializer,
            );
        let mut var_fileExtension = <String>::sse_decode(deserializer);
        let mut var_name = <String>::sse_decode(deserializer);
        let mut var_description = <String>::sse_decode(deserializer);
        let mut var_modifiers =
            <Vec<crate::api::ssot_recipe::edit_doc_api::FrbRecipeModifier>>::sse_decode(
                deserializer,
            );
        return crate::api::ssot_recipe::edit_doc_api::FrbSavedFilterStackDocument {
            format: var_format,
            file_extension: var_fileExtension,
            name: var_name,
            description: var_description,
            modifiers: var_modifiers,
        };
    }
}

impl SseDecode for crate::api::ssot_recipe::edit_doc_api::FrbVideoGradeKeyframe {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_timeFraction = <f32>::sse_decode(deserializer);
        let mut var_stockId = <Option<crate::presets::FilmStockId>>::sse_decode(deserializer);
        let mut var_recipe = <crate::recipe::FilmRecipe>::sse_decode(deserializer);
        let mut var_cropZoom = <f32>::sse_decode(deserializer);
        let mut var_panX = <f32>::sse_decode(deserializer);
        let mut var_panY = <f32>::sse_decode(deserializer);
        let mut var_easing =
            <crate::video_pipeline::keyframes::KeyframeEasing>::sse_decode(deserializer);
        return crate::api::ssot_recipe::edit_doc_api::FrbVideoGradeKeyframe {
            time_fraction: var_timeFraction,
            stock_id: var_stockId,
            recipe: var_recipe,
            crop_zoom: var_cropZoom,
            pan_x: var_panX,
            pan_y: var_panY,
            easing: var_easing,
        };
    }
}

impl SseDecode for crate::api::FrbWindowsCameraDevice {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_friendlyName = <String>::sse_decode(deserializer);
        let mut var_alternativeName = <Option<String>>::sse_decode(deserializer);
        let mut var_lensFacing =
            <crate::capture::orientation::LensFacing>::sse_decode(deserializer);
        return crate::api::FrbWindowsCameraDevice {
            friendly_name: var_friendlyName,
            alternative_name: var_alternativeName,
            lens_facing: var_lensFacing,
        };
    }
}

impl SseDecode for crate::api::FrbWindowsCameraFormat {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_codecOrPixelFormat = <String>::sse_decode(deserializer);
        let mut var_width = <u32>::sse_decode(deserializer);
        let mut var_height = <u32>::sse_decode(deserializer);
        let mut var_maxFps = <f32>::sse_decode(deserializer);
        return crate::api::FrbWindowsCameraFormat {
            codec_or_pixel_format: var_codecOrPixelFormat,
            width: var_width,
            height: var_height,
            max_fps: var_maxFps,
        };
    }
}

impl SseDecode for crate::recipe::color_curves::FreeformSplineCurve {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_points =
            <Vec<crate::recipe::color_curves::SplineControlPoint>>::sse_decode(deserializer);
        return crate::recipe::color_curves::FreeformSplineCurve { points: var_points };
    }
}

impl SseDecode for crate::recipe::color_curves::GamutWarningSpace {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::recipe::color_curves::GamutWarningSpace::Off,
            1 => crate::recipe::color_curves::GamutWarningSpace::Rec709,
            2 => crate::recipe::color_curves::GamutWarningSpace::DisplayP3,
            3 => crate::recipe::color_curves::GamutWarningSpace::Rec2020,
            4 => crate::recipe::color_curves::GamutWarningSpace::SpectralLocus,
            _ => unreachable!("Invalid variant for GamutWarningSpace: {}", inner),
        };
    }
}

impl SseDecode for crate::capture::gps::GpsCoordinates {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_latitudeDeg = <f64>::sse_decode(deserializer);
        let mut var_longitudeDeg = <f64>::sse_decode(deserializer);
        let mut var_altitudeM = <Option<f64>>::sse_decode(deserializer);
        let mut var_timestampUtcUnixS = <Option<u64>>::sse_decode(deserializer);
        return crate::capture::gps::GpsCoordinates {
            latitude_deg: var_latitudeDeg,
            longitude_deg: var_longitudeDeg,
            altitude_m: var_altitudeM,
            timestamp_utc_unix_s: var_timestampUtcUnixS,
        };
    }
}

impl SseDecode for crate::capture::gps::GpsTaggingMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::capture::gps::GpsTaggingMode::Off,
            1 => crate::capture::gps::GpsTaggingMode::On,
            _ => unreachable!("Invalid variant for GpsTaggingMode: {}", inner),
        };
    }
}

impl SseDecode for crate::recipe::optics_and_emulsion::GraduatedNdRecipe {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_densityStops = <f32>::sse_decode(deserializer);
        let mut var_anchorX = <f32>::sse_decode(deserializer);
        let mut var_anchorY = <f32>::sse_decode(deserializer);
        let mut var_angleDeg = <f32>::sse_decode(deserializer);
        let mut var_softness = <f32>::sse_decode(deserializer);
        let mut var_tintRgb = <[f32; 3]>::sse_decode(deserializer);
        return crate::recipe::optics_and_emulsion::GraduatedNdRecipe {
            density_stops: var_densityStops,
            anchor_x: var_anchorX,
            anchor_y: var_anchorY,
            angle_deg: var_angleDeg,
            softness: var_softness,
            tint_rgb: var_tintRgb,
        };
    }
}

impl SseDecode for crate::capture::orientation::GravitySource {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::capture::orientation::GravitySource::Gravity,
            1 => crate::capture::orientation::GravitySource::Accelerometer,
            2 => crate::capture::orientation::GravitySource::Fixed,
            _ => unreachable!("Invalid variant for GravitySource: {}", inner),
        };
    }
}

impl SseDecode for crate::capture::orientation::GravityVector {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_x = <f32>::sse_decode(deserializer);
        let mut var_y = <f32>::sse_decode(deserializer);
        let mut var_z = <f32>::sse_decode(deserializer);
        let mut var_source = <crate::capture::orientation::GravitySource>::sse_decode(deserializer);
        return crate::capture::orientation::GravityVector {
            x: var_x,
            y: var_y,
            z: var_z,
            source: var_source,
        };
    }
}

impl SseDecode for crate::recipe::optics_and_emulsion::HalationResponseMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::recipe::optics_and_emulsion::HalationResponseMode::Additive,
            1 => crate::recipe::optics_and_emulsion::HalationResponseMode::EnergyConserving,
            _ => unreachable!("Invalid variant for HalationResponseMode: {}", inner),
        };
    }
}

impl SseDecode for crate::capture::af_tracking::HardwareFaceRect {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_centerXNorm = <f32>::sse_decode(deserializer);
        let mut var_centerYNorm = <f32>::sse_decode(deserializer);
        let mut var_widthNorm = <f32>::sse_decode(deserializer);
        let mut var_heightNorm = <f32>::sse_decode(deserializer);
        let mut var_confidence = <f32>::sse_decode(deserializer);
        return crate::capture::af_tracking::HardwareFaceRect {
            center_x_norm: var_centerXNorm,
            center_y_norm: var_centerYNorm,
            width_norm: var_widthNorm,
            height_norm: var_heightNorm,
            confidence: var_confidence,
        };
    }
}

impl SseDecode for crate::api::video::HardwareLogSource {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::api::video::HardwareLogSource::None,
            1 => crate::api::video::HardwareLogSource::AppleLog,
            2 => crate::api::video::HardwareLogSource::Hlg10,
            3 => crate::api::video::HardwareLogSource::FilmicLogFromRaw,
            _ => unreachable!("Invalid variant for HardwareLogSource: {}", inner),
        };
    }
}

impl SseDecode for crate::recipe::optics_and_emulsion::HighlightReconstructConfig {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_mode =
            <crate::recipe::optics_and_emulsion::HighlightReconstructMode>::sse_decode(
                deserializer,
            );
        let mut var_whiteLevelScale = <f32>::sse_decode(deserializer);
        let mut var_desatStrength = <f32>::sse_decode(deserializer);
        let mut var_softness = <f32>::sse_decode(deserializer);
        return crate::recipe::optics_and_emulsion::HighlightReconstructConfig {
            mode: var_mode,
            white_level_scale: var_whiteLevelScale,
            desat_strength: var_desatStrength,
            softness: var_softness,
        };
    }
}

impl SseDecode for crate::recipe::optics_and_emulsion::HighlightReconstructMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::recipe::optics_and_emulsion::HighlightReconstructMode::Off,
            1 => crate::recipe::optics_and_emulsion::HighlightReconstructMode::OpposedOnly,
            2 => crate::recipe::optics_and_emulsion::HighlightReconstructMode::AutoPyramid,
            3 => crate::recipe::optics_and_emulsion::HighlightReconstructMode::ForcePyramid,
            _ => unreachable!("Invalid variant for HighlightReconstructMode: {}", inner),
        };
    }
}

impl SseDecode for crate::capture::orientation::HorizonLevelMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::capture::orientation::HorizonLevelMode::Unavailable,
            1 => crate::capture::orientation::HorizonLevelMode::Horizon,
            2 => crate::capture::orientation::HorizonLevelMode::DutchAngle,
            3 => crate::capture::orientation::HorizonLevelMode::Plumb,
            _ => unreachable!("Invalid variant for HorizonLevelMode: {}", inner),
        };
    }
}

impl SseDecode for crate::capture::orientation::HorizonLevelState {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_orientation =
            <crate::capture::orientation::CaptureOrientation>::sse_decode(deserializer);
        let mut var_mode =
            <crate::capture::orientation::HorizonLevelMode>::sse_decode(deserializer);
        let mut var_rollDegrees = <f32>::sse_decode(deserializer);
        let mut var_plumbXNorm = <f32>::sse_decode(deserializer);
        let mut var_plumbYNorm = <f32>::sse_decode(deserializer);
        let mut var_isLevel = <bool>::sse_decode(deserializer);
        return crate::capture::orientation::HorizonLevelState {
            orientation: var_orientation,
            mode: var_mode,
            roll_degrees: var_rollDegrees,
            plumb_x_norm: var_plumbXNorm,
            plumb_y_norm: var_plumbYNorm,
            is_level: var_isLevel,
        };
    }
}

impl SseDecode for i16 {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        deserializer.cursor.read_i16::<NativeEndian>().unwrap()
    }
}

impl SseDecode for i32 {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        deserializer.cursor.read_i32::<NativeEndian>().unwrap()
    }
}

impl SseDecode for i64 {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        deserializer.cursor.read_i64::<NativeEndian>().unwrap()
    }
}

impl SseDecode for crate::api::ssot_camera::ImuOrientationState {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_initialized = <bool>::sse_decode(deserializer);
        let mut var_rollDeg = <f64>::sse_decode(deserializer);
        let mut var_pitchDeg = <f64>::sse_decode(deserializer);
        let mut var_gyroMotionMagnitudeRadS = <f64>::sse_decode(deserializer);
        let mut var_filteredGravityX = <f64>::sse_decode(deserializer);
        let mut var_filteredGravityY = <f64>::sse_decode(deserializer);
        let mut var_filteredGravityZ = <f64>::sse_decode(deserializer);
        return crate::api::ssot_camera::ImuOrientationState {
            initialized: var_initialized,
            roll_deg: var_rollDeg,
            pitch_deg: var_pitchDeg,
            gyro_motion_magnitude_rad_s: var_gyroMotionMagnitudeRadS,
            filtered_gravity_x: var_filteredGravityX,
            filtered_gravity_y: var_filteredGravityY,
            filtered_gravity_z: var_filteredGravityZ,
        };
    }
}

impl SseDecode for crate::api::ssot_camera::ImuSampleInput {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_accelX = <f64>::sse_decode(deserializer);
        let mut var_accelY = <f64>::sse_decode(deserializer);
        let mut var_accelZ = <f64>::sse_decode(deserializer);
        let mut var_gyroXRadS = <f64>::sse_decode(deserializer);
        let mut var_gyroYRadS = <f64>::sse_decode(deserializer);
        let mut var_gyroZRadS = <f64>::sse_decode(deserializer);
        let mut var_dtSeconds = <f64>::sse_decode(deserializer);
        let mut var_complementaryAlpha = <f64>::sse_decode(deserializer);
        return crate::api::ssot_camera::ImuSampleInput {
            accel_x: var_accelX,
            accel_y: var_accelY,
            accel_z: var_accelZ,
            gyro_x_rad_s: var_gyroXRadS,
            gyro_y_rad_s: var_gyroYRadS,
            gyro_z_rad_s: var_gyroZRadS,
            dt_seconds: var_dtSeconds,
            complementary_alpha: var_complementaryAlpha,
        };
    }
}

impl SseDecode for crate::color_science::infrared::InfraredMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::color_science::infrared::InfraredMode::None,
            1 => crate::color_science::infrared::InfraredMode::AerochromeEir,
            2 => crate::color_science::infrared::InfraredMode::WoodEffectBw,
            3 => crate::color_science::infrared::InfraredMode::SuperColor590,
            _ => unreachable!("Invalid variant for InfraredMode: {}", inner),
        };
    }
}

impl SseDecode for crate::video_pipeline::keyframes::KeyframeEasing {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::video_pipeline::keyframes::KeyframeEasing::Linear,
            1 => crate::video_pipeline::keyframes::KeyframeEasing::Step,
            2 => crate::video_pipeline::keyframes::KeyframeEasing::EaseIn,
            3 => crate::video_pipeline::keyframes::KeyframeEasing::EaseOut,
            4 => crate::video_pipeline::keyframes::KeyframeEasing::Smoothstep,
            _ => unreachable!("Invalid variant for KeyframeEasing: {}", inner),
        };
    }
}

impl SseDecode for crate::recipe::LensCorrectionMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::recipe::LensCorrectionMode::Auto,
            1 => crate::recipe::LensCorrectionMode::Off,
            _ => unreachable!("Invalid variant for LensCorrectionMode: {}", inner),
        };
    }
}

impl SseDecode for crate::capture::orientation::LensFacing {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::capture::orientation::LensFacing::Back,
            1 => crate::capture::orientation::LensFacing::Front,
            2 => crate::capture::orientation::LensFacing::External,
            _ => unreachable!("Invalid variant for LensFacing: {}", inner),
        };
    }
}

impl SseDecode for crate::capture::lens::LensRoute {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_physicalCameraId = <String>::sse_decode(deserializer);
        let mut var_cropFactor = <f32>::sse_decode(deserializer);
        let mut var_equivalentFocalMm = <f32>::sse_decode(deserializer);
        let mut var_effectiveMegapixels = <f32>::sse_decode(deserializer);
        return crate::capture::lens::LensRoute {
            physical_camera_id: var_physicalCameraId,
            crop_factor: var_cropFactor,
            equivalent_focal_mm: var_equivalentFocalMm,
            effective_megapixels: var_effectiveMegapixels,
        };
    }
}

impl SseDecode for Vec<String> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = Vec::with_capacity(len_ as usize);
        for idx_ in 0..len_ {
            ans_.push(<String>::sse_decode(deserializer));
        }
        return ans_;
    }
}

impl SseDecode for Vec<crate::api::ssot_camera::CameraLensRoutingCandidate> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = Vec::with_capacity(len_ as usize);
        for idx_ in 0..len_ {
            ans_.push(
                <crate::api::ssot_camera::CameraLensRoutingCandidate>::sse_decode(deserializer),
            );
        }
        return ans_;
    }
}

impl SseDecode for Vec<crate::recipe::FilmRecipe> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = Vec::with_capacity(len_ as usize);
        for idx_ in 0..len_ {
            ans_.push(<crate::recipe::FilmRecipe>::sse_decode(deserializer));
        }
        return ans_;
    }
}

impl SseDecode for Vec<crate::presets::FilmStockPreset> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = Vec::with_capacity(len_ as usize);
        for idx_ in 0..len_ {
            ans_.push(<crate::presets::FilmStockPreset>::sse_decode(deserializer));
        }
        return ans_;
    }
}

impl SseDecode for Vec<crate::api::lut_export::FrbLutExportArtifact> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = Vec::with_capacity(len_ as usize);
        for idx_ in 0..len_ {
            ans_.push(<crate::api::lut_export::FrbLutExportArtifact>::sse_decode(
                deserializer,
            ));
        }
        return ans_;
    }
}

impl SseDecode for Vec<crate::api::ssot_recipe::edit_doc_api::FrbRecipeModifier> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = Vec::with_capacity(len_ as usize);
        for idx_ in 0..len_ {
            ans_.push(
                <crate::api::ssot_recipe::edit_doc_api::FrbRecipeModifier>::sse_decode(
                    deserializer,
                ),
            );
        }
        return ans_;
    }
}

impl SseDecode for Vec<crate::api::ssot_recipe::edit_doc_api::FrbVideoGradeKeyframe> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = Vec::with_capacity(len_ as usize);
        for idx_ in 0..len_ {
            ans_.push(
                <crate::api::ssot_recipe::edit_doc_api::FrbVideoGradeKeyframe>::sse_decode(
                    deserializer,
                ),
            );
        }
        return ans_;
    }
}

impl SseDecode for Vec<crate::api::FrbWindowsCameraDevice> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = Vec::with_capacity(len_ as usize);
        for idx_ in 0..len_ {
            ans_.push(<crate::api::FrbWindowsCameraDevice>::sse_decode(
                deserializer,
            ));
        }
        return ans_;
    }
}

impl SseDecode for Vec<crate::api::FrbWindowsCameraFormat> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = Vec::with_capacity(len_ as usize);
        for idx_ in 0..len_ {
            ans_.push(<crate::api::FrbWindowsCameraFormat>::sse_decode(
                deserializer,
            ));
        }
        return ans_;
    }
}

impl SseDecode for Vec<crate::capture::af_tracking::HardwareFaceRect> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = Vec::with_capacity(len_ as usize);
        for idx_ in 0..len_ {
            ans_.push(<crate::capture::af_tracking::HardwareFaceRect>::sse_decode(
                deserializer,
            ));
        }
        return ans_;
    }
}

impl SseDecode for Vec<crate::capture::lens::LensRoute> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = Vec::with_capacity(len_ as usize);
        for idx_ in 0..len_ {
            ans_.push(<crate::capture::lens::LensRoute>::sse_decode(deserializer));
        }
        return ans_;
    }
}

impl SseDecode for Vec<Vec<u16>> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = Vec::with_capacity(len_ as usize);
        for idx_ in 0..len_ {
            ans_.push(<Vec<u16>>::sse_decode(deserializer));
        }
        return ans_;
    }
}

impl SseDecode for Vec<Vec<u8>> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = Vec::with_capacity(len_ as usize);
        for idx_ in 0..len_ {
            ans_.push(<Vec<u8>>::sse_decode(deserializer));
        }
        return ans_;
    }
}

impl SseDecode for Vec<crate::recipe::local_layers::LocalAdjustmentLayer> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = Vec::with_capacity(len_ as usize);
        for idx_ in 0..len_ {
            ans_.push(
                <crate::recipe::local_layers::LocalAdjustmentLayer>::sse_decode(deserializer),
            );
        }
        return ans_;
    }
}

impl SseDecode for Vec<crate::recipe::local_layers::MagicMaskSeed> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = Vec::with_capacity(len_ as usize);
        for idx_ in 0..len_ {
            ans_.push(<crate::recipe::local_layers::MagicMaskSeed>::sse_decode(
                deserializer,
            ));
        }
        return ans_;
    }
}

impl SseDecode for Vec<crate::recipe::edit_document::modifiers::ModifierKind> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = Vec::with_capacity(len_ as usize);
        for idx_ in 0..len_ {
            ans_.push(
                <crate::recipe::edit_document::modifiers::ModifierKind>::sse_decode(deserializer),
            );
        }
        return ans_;
    }
}

impl SseDecode for Vec<crate::capture::lens::PhysicalCamera> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = Vec::with_capacity(len_ as usize);
        for idx_ in 0..len_ {
            ans_.push(<crate::capture::lens::PhysicalCamera>::sse_decode(
                deserializer,
            ));
        }
        return ans_;
    }
}

impl SseDecode for Vec<f32> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = Vec::with_capacity(len_ as usize);
        for idx_ in 0..len_ {
            ans_.push(<f32>::sse_decode(deserializer));
        }
        return ans_;
    }
}

impl SseDecode for Vec<u16> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = Vec::with_capacity(len_ as usize);
        for idx_ in 0..len_ {
            ans_.push(<u16>::sse_decode(deserializer));
        }
        return ans_;
    }
}

impl SseDecode for Vec<u32> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = Vec::with_capacity(len_ as usize);
        for idx_ in 0..len_ {
            ans_.push(<u32>::sse_decode(deserializer));
        }
        return ans_;
    }
}

impl SseDecode for Vec<u8> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = Vec::with_capacity(len_ as usize);
        for idx_ in 0..len_ {
            ans_.push(<u8>::sse_decode(deserializer));
        }
        return ans_;
    }
}

impl SseDecode for Vec<crate::recipe::edit_document::selective_merge::RecipeCopyCategory> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = Vec::with_capacity(len_ as usize);
        for idx_ in 0..len_ {
            ans_.push(
                <crate::recipe::edit_document::selective_merge::RecipeCopyCategory>::sse_decode(
                    deserializer,
                ),
            );
        }
        return ans_;
    }
}

impl SseDecode for Vec<crate::recipe::color_curves::SplineControlPoint> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = Vec::with_capacity(len_ as usize);
        for idx_ in 0..len_ {
            ans_.push(<crate::recipe::color_curves::SplineControlPoint>::sse_decode(deserializer));
        }
        return ans_;
    }
}

impl SseDecode for Vec<crate::recipe::grading_extensions::SpotHealStroke> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = Vec::with_capacity(len_ as usize);
        for idx_ in 0..len_ {
            ans_.push(
                <crate::recipe::grading_extensions::SpotHealStroke>::sse_decode(deserializer),
            );
        }
        return ans_;
    }
}

impl SseDecode for Vec<crate::capture::qr::thumbnails::StockCatalogThumbnail> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = Vec::with_capacity(len_ as usize);
        for idx_ in 0..len_ {
            ans_.push(
                <crate::capture::qr::thumbnails::StockCatalogThumbnail>::sse_decode(deserializer),
            );
        }
        return ans_;
    }
}

impl SseDecode for Vec<crate::recipe::grading_extensions::TargetedColorSlice> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = Vec::with_capacity(len_ as usize);
        for idx_ in 0..len_ {
            ans_.push(
                <crate::recipe::grading_extensions::TargetedColorSlice>::sse_decode(deserializer),
            );
        }
        return ans_;
    }
}

impl SseDecode for Vec<crate::scopes::WaveformColumn> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = Vec::with_capacity(len_ as usize);
        for idx_ in 0..len_ {
            ans_.push(<crate::scopes::WaveformColumn>::sse_decode(deserializer));
        }
        return ans_;
    }
}

impl SseDecode for crate::api::LiveViewfinderFrame {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_width = <u32>::sse_decode(deserializer);
        let mut var_height = <u32>::sse_decode(deserializer);
        let mut var_gradedBmpBytes = <Vec<u8>>::sse_decode(deserializer);
        let mut var_ungradedBmpBytes = <Vec<u8>>::sse_decode(deserializer);
        let mut var_scopes = <crate::scopes::FrameScopes>::sse_decode(deserializer);
        let mut var_executionBackend = <String>::sse_decode(deserializer);
        let mut var_processingTimeMs = <f32>::sse_decode(deserializer);
        return crate::api::LiveViewfinderFrame {
            width: var_width,
            height: var_height,
            graded_bmp_bytes: var_gradedBmpBytes,
            ungraded_bmp_bytes: var_ungradedBmpBytes,
            scopes: var_scopes,
            execution_backend: var_executionBackend,
            processing_time_ms: var_processingTimeMs,
        };
    }
}

impl SseDecode for crate::api::viewfinder::LiveViewfinderFrameRequest {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_scene = <crate::scopes::SyntheticScenePreset>::sse_decode(deserializer);
        let mut var_width = <u32>::sse_decode(deserializer);
        let mut var_height = <u32>::sse_decode(deserializer);
        let mut var_recipe = <crate::recipe::FilmRecipe>::sse_decode(deserializer);
        let mut var_stockId = <Option<crate::presets::FilmStockId>>::sse_decode(deserializer);
        let mut var_iso = <u32>::sse_decode(deserializer);
        let mut var_shutterSpeedS = <f32>::sse_decode(deserializer);
        let mut var_focusDistanceM = <f32>::sse_decode(deserializer);
        let mut var_timeSec = <f32>::sse_decode(deserializer);
        let mut var_useBayerRawPipeline = <bool>::sse_decode(deserializer);
        return crate::api::viewfinder::LiveViewfinderFrameRequest {
            scene: var_scene,
            width: var_width,
            height: var_height,
            recipe: var_recipe,
            stock_id: var_stockId,
            iso: var_iso,
            shutter_speed_s: var_shutterSpeedS,
            focus_distance_m: var_focusDistanceM,
            time_sec: var_timeSec,
            use_bayer_raw_pipeline: var_useBayerRawPipeline,
        };
    }
}
