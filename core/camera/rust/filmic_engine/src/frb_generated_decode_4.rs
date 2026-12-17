use super::*;

impl SseDecode for crate::recipe::local_layers::LocalAdjustmentLayer {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_enabled = <bool>::sse_decode(deserializer);
        let mut var_kind = <crate::recipe::local_layers::LocalMaskKind>::sse_decode(deserializer);
        let mut var_opacity = <f32>::sse_decode(deserializer);
        let mut var_invert = <bool>::sse_decode(deserializer);
        let mut var_showMaskOverlay = <bool>::sse_decode(deserializer);
        let mut var_feather = <f32>::sse_decode(deserializer);
        let mut var_selectivity = <f32>::sse_decode(deserializer);
        let mut var_startX = <f32>::sse_decode(deserializer);
        let mut var_startY = <f32>::sse_decode(deserializer);
        let mut var_endX = <f32>::sse_decode(deserializer);
        let mut var_endY = <f32>::sse_decode(deserializer);
        let mut var_centerX = <f32>::sse_decode(deserializer);
        let mut var_centerY = <f32>::sse_decode(deserializer);
        let mut var_radiusX = <f32>::sse_decode(deserializer);
        let mut var_radiusY = <f32>::sse_decode(deserializer);
        let mut var_lumaMin = <f32>::sse_decode(deserializer);
        let mut var_lumaMax = <f32>::sse_decode(deserializer);
        let mut var_seeds =
            <Vec<crate::recipe::local_layers::MagicMaskSeed>>::sse_decode(deserializer);
        let mut var_exposureEv = <f32>::sse_decode(deserializer);
        let mut var_contrast = <f32>::sse_decode(deserializer);
        let mut var_highlights = <f32>::sse_decode(deserializer);
        let mut var_shadows = <f32>::sse_decode(deserializer);
        let mut var_tempShift = <f32>::sse_decode(deserializer);
        let mut var_tintShift = <f32>::sse_decode(deserializer);
        let mut var_saturation = <f32>::sse_decode(deserializer);
        let mut var_clarity = <f32>::sse_decode(deserializer);
        let mut var_dehaze = <f32>::sse_decode(deserializer);
        return crate::recipe::local_layers::LocalAdjustmentLayer {
            enabled: var_enabled,
            kind: var_kind,
            opacity: var_opacity,
            invert: var_invert,
            show_mask_overlay: var_showMaskOverlay,
            feather: var_feather,
            selectivity: var_selectivity,
            start_x: var_startX,
            start_y: var_startY,
            end_x: var_endX,
            end_y: var_endY,
            center_x: var_centerX,
            center_y: var_centerY,
            radius_x: var_radiusX,
            radius_y: var_radiusY,
            luma_min: var_lumaMin,
            luma_max: var_lumaMax,
            seeds: var_seeds,
            exposure_ev: var_exposureEv,
            contrast: var_contrast,
            highlights: var_highlights,
            shadows: var_shadows,
            temp_shift: var_tempShift,
            tint_shift: var_tintShift,
            saturation: var_saturation,
            clarity: var_clarity,
            dehaze: var_dehaze,
        };
    }
}

impl SseDecode for crate::recipe::optics_and_emulsion::LocalContrastMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::recipe::optics_and_emulsion::LocalContrastMode::EdgeAwarePyramid,
            1 => crate::recipe::optics_and_emulsion::LocalContrastMode::FastLocalLaplacian,
            _ => unreachable!("Invalid variant for LocalContrastMode: {}", inner),
        };
    }
}

impl SseDecode for crate::recipe::optics_and_emulsion::LocalLaplacianConfig {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_detailFine = <f32>::sse_decode(deserializer);
        let mut var_detailMedium = <f32>::sse_decode(deserializer);
        let mut var_detailCoarse = <f32>::sse_decode(deserializer);
        let mut var_edgeSigma = <f32>::sse_decode(deserializer);
        let mut var_shadowLift = <f32>::sse_decode(deserializer);
        let mut var_highlightPull = <f32>::sse_decode(deserializer);
        return crate::recipe::optics_and_emulsion::LocalLaplacianConfig {
            detail_fine: var_detailFine,
            detail_medium: var_detailMedium,
            detail_coarse: var_detailCoarse,
            edge_sigma: var_edgeSigma,
            shadow_lift: var_shadowLift,
            highlight_pull: var_highlightPull,
        };
    }
}

impl SseDecode for crate::recipe::local_layers::LocalMaskKind {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::recipe::local_layers::LocalMaskKind::MagicSelect,
            1 => crate::recipe::local_layers::LocalMaskKind::SkyAuto,
            2 => crate::recipe::local_layers::LocalMaskKind::SkinAuto,
            3 => crate::recipe::local_layers::LocalMaskKind::LinearGradient,
            4 => crate::recipe::local_layers::LocalMaskKind::RadialGradient,
            5 => crate::recipe::local_layers::LocalMaskKind::LumaRange,
            _ => unreachable!("Invalid variant for LocalMaskKind: {}", inner),
        };
    }
}

impl SseDecode for crate::api::loupe_roi::LoupeRoiCropResult {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_width = <u32>::sse_decode(deserializer);
        let mut var_height = <u32>::sse_decode(deserializer);
        let mut var_fullWidth = <u32>::sse_decode(deserializer);
        let mut var_fullHeight = <u32>::sse_decode(deserializer);
        let mut var_bmpBytes = <Vec<u8>>::sse_decode(deserializer);
        return crate::api::loupe_roi::LoupeRoiCropResult {
            width: var_width,
            height: var_height,
            full_width: var_fullWidth,
            full_height: var_fullHeight,
            bmp_bytes: var_bmpBytes,
        };
    }
}

impl SseDecode for crate::color_science::aces_cct::LutHeaderProfile {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::color_science::aces_cct::LutHeaderProfile::Standard,
            1 => crate::color_science::aces_cct::LutHeaderProfile::LumixRealTimeVLog,
            _ => unreachable!("Invalid variant for LutHeaderProfile: {}", inner),
        };
    }
}

impl SseDecode for crate::color_science::aces_cct::LutInputSpace {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::color_science::aces_cct::LutInputSpace::Srgb,
            1 => crate::color_science::aces_cct::LutInputSpace::LinearRec2020,
            2 => crate::color_science::aces_cct::LutInputSpace::AcesCct,
            3 => crate::color_science::aces_cct::LutInputSpace::AppleLog,
            4 => crate::color_science::aces_cct::LutInputSpace::HlgBt2408,
            5 => crate::color_science::aces_cct::LutInputSpace::SonySLog3,
            6 => crate::color_science::aces_cct::LutInputSpace::FujiFLog2,
            7 => crate::color_science::aces_cct::LutInputSpace::PanasonicVLog,
            8 => crate::color_science::aces_cct::LutInputSpace::ArriLogC3,
            9 => crate::color_science::aces_cct::LutInputSpace::ArriLogC4,
            10 => crate::color_science::aces_cct::LutInputSpace::RedLog3G10,
            11 => crate::color_science::aces_cct::LutInputSpace::DaVinciIntermediate,
            12 => crate::color_science::aces_cct::LutInputSpace::FilmLightTLog,
            _ => unreachable!("Invalid variant for LutInputSpace: {}", inner),
        };
    }
}

impl SseDecode for crate::recipe::local_layers::MagicMaskSeed {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_x = <f32>::sse_decode(deserializer);
        let mut var_y = <f32>::sse_decode(deserializer);
        let mut var_isPositive = <bool>::sse_decode(deserializer);
        return crate::recipe::local_layers::MagicMaskSeed {
            x: var_x,
            y: var_y,
            is_positive: var_isPositive,
        };
    }
}

impl SseDecode for crate::api::manifest::ManifestCodecError {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_kind = <crate::api::manifest::ManifestCodecErrorKind>::sse_decode(deserializer);
        let mut var_detail = <String>::sse_decode(deserializer);
        return crate::api::manifest::ManifestCodecError {
            kind: var_kind,
            detail: var_detail,
        };
    }
}

impl SseDecode for crate::api::manifest::ManifestCodecErrorKind {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::api::manifest::ManifestCodecErrorKind::MalformedJson,
            1 => crate::api::manifest::ManifestCodecErrorKind::MissingFormatVersion,
            2 => crate::api::manifest::ManifestCodecErrorKind::UnsupportedFormatVersion,
            3 => crate::api::manifest::ManifestCodecErrorKind::InvalidSchema,
            4 => crate::api::manifest::ManifestCodecErrorKind::InvalidManifest,
            5 => crate::api::manifest::ManifestCodecErrorKind::EncodeFailed,
            _ => unreachable!("Invalid variant for ManifestCodecErrorKind: {}", inner),
        };
    }
}

impl SseDecode for crate::capture::exposure_limits::MeteredExposureInput {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_shutterS = <f64>::sse_decode(deserializer);
        let mut var_iso = <u32>::sse_decode(deserializer);
        let mut var_focalLengthMm = <f32>::sse_decode(deserializer);
        return crate::capture::exposure_limits::MeteredExposureInput {
            shutter_s: var_shutterS,
            iso: var_iso,
            focal_length_mm: var_focalLengthMm,
        };
    }
}

impl SseDecode for crate::recipe::edit_document::modifiers::ModifierBlendMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::recipe::edit_document::modifiers::ModifierBlendMode::RelativeDelta,
            1 => crate::recipe::edit_document::modifiers::ModifierBlendMode::Override,
            2 => crate::recipe::edit_document::modifiers::ModifierBlendMode::StripToZero,
            _ => unreachable!("Invalid variant for ModifierBlendMode: {}", inner),
        };
    }
}

impl SseDecode for crate::recipe::edit_document::modifiers::ModifierKind {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::recipe::edit_document::modifiers::ModifierKind::FilmGrain,
            1 => crate::recipe::edit_document::modifiers::ModifierKind::Halation,
            2 => crate::recipe::edit_document::modifiers::ModifierKind::OpticalMist,
            3 => crate::recipe::edit_document::modifiers::ModifierKind::GlassDiffusion,
            4 => crate::recipe::edit_document::modifiers::ModifierKind::SpectralGlass,
            5 => crate::recipe::edit_document::modifiers::ModifierKind::MonoContrastGlass,
            6 => crate::recipe::edit_document::modifiers::ModifierKind::Infrared,
            7 => crate::recipe::edit_document::modifiers::ModifierKind::LightLeak,
            8 => crate::recipe::edit_document::modifiers::ModifierKind::Vignette,
            9 => crate::recipe::edit_document::modifiers::ModifierKind::LensFlare,
            10 => crate::recipe::edit_document::modifiers::ModifierKind::Clarity,
            11 => crate::recipe::edit_document::modifiers::ModifierKind::Dehaze,
            12 => crate::recipe::edit_document::modifiers::ModifierKind::Denoise,
            13 => crate::recipe::edit_document::modifiers::ModifierKind::PushPull,
            14 => crate::recipe::edit_document::modifiers::ModifierKind::CrossProcess,
            15 => crate::recipe::edit_document::modifiers::ModifierKind::BleachBypass,
            16 => crate::recipe::edit_document::modifiers::ModifierKind::PaperToner,
            17 => crate::recipe::edit_document::modifiers::ModifierKind::Solarization,
            18 => crate::recipe::edit_document::modifiers::ModifierKind::CustomCubeLut,
            19 => crate::recipe::edit_document::modifiers::ModifierKind::PrintFrame,
            _ => unreachable!("Invalid variant for ModifierKind: {}", inner),
        };
    }
}

impl SseDecode for crate::recipe::edit_document::modifiers::ModifierMediaSupport {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::recipe::edit_document::modifiers::ModifierMediaSupport::PhotoAndVideo,
            1 => crate::recipe::edit_document::modifiers::ModifierMediaSupport::StillPhotoOnly,
            _ => unreachable!("Invalid variant for ModifierMediaSupport: {}", inner),
        };
    }
}

impl SseDecode for crate::recipe::edit_document::modifiers::ModifierStageScope {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::recipe::edit_document::modifiers::ModifierStageScope::LensAttachment,
            1 => crate::recipe::edit_document::modifiers::ModifierStageScope::LabProcess,
            2 => crate::recipe::edit_document::modifiers::ModifierStageScope::TextureAndDetail,
            3 => crate::recipe::edit_document::modifiers::ModifierStageScope::FinishOverlay,
            _ => unreachable!("Invalid variant for ModifierStageScope: {}", inner),
        };
    }
}

impl SseDecode for crate::recipe::MonitoringOverlays {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_zebraStripesEnabled = <bool>::sse_decode(deserializer);
        let mut var_falseColorEnabled = <bool>::sse_decode(deserializer);
        let mut var_waveformEnabled = <bool>::sse_decode(deserializer);
        return crate::recipe::MonitoringOverlays {
            zebra_stripes_enabled: var_zebraStripesEnabled,
            false_color_enabled: var_falseColorEnabled,
            waveform_enabled: var_waveformEnabled,
        };
    }
}

impl SseDecode for crate::recipe::MonoContrastFilter {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::recipe::MonoContrastFilter::None,
            1 => crate::recipe::MonoContrastFilter::Yellow,
            2 => crate::recipe::MonoContrastFilter::Orange,
            3 => crate::recipe::MonoContrastFilter::Red,
            4 => crate::recipe::MonoContrastFilter::Green,
            _ => unreachable!("Invalid variant for MonoContrastFilter: {}", inner),
        };
    }
}

impl SseDecode for crate::pipeline::multi_exposure::MultiExposureBlendMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::pipeline::multi_exposure::MultiExposureBlendMode::Additive,
            1 => crate::pipeline::multi_exposure::MultiExposureBlendMode::Average,
            2 => crate::pipeline::multi_exposure::MultiExposureBlendMode::Darken,
            3 => crate::pipeline::multi_exposure::MultiExposureBlendMode::Lighten,
            4 => crate::pipeline::multi_exposure::MultiExposureBlendMode::Screen,
            5 => crate::pipeline::multi_exposure::MultiExposureBlendMode::Multiply,
            6 => crate::pipeline::multi_exposure::MultiExposureBlendMode::Photometric,
            _ => unreachable!("Invalid variant for MultiExposureBlendMode: {}", inner),
        };
    }
}

impl SseDecode for crate::recipe::edit_document::NegativeDevelopState {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_iso = <u32>::sse_decode(deserializer);
        let mut var_exposureTimeNs = <u64>::sse_decode(deserializer);
        let mut var_blackLevel = <f32>::sse_decode(deserializer);
        let mut var_dpcThreshold = <f32>::sse_decode(deserializer);
        let mut var_gicThreshold = <f32>::sse_decode(deserializer);
        let mut var_highlightReconstruct =
            <crate::recipe::optics_and_emulsion::HighlightReconstructConfig>::sse_decode(
                deserializer,
            );
        let mut var_lensShadingR = <f32>::sse_decode(deserializer);
        let mut var_lensShadingG = <f32>::sse_decode(deserializer);
        let mut var_lensShadingB = <f32>::sse_decode(deserializer);
        let mut var_facePriorityWeight = <f32>::sse_decode(deserializer);
        let mut var_time = <f32>::sse_decode(deserializer);
        let mut var_logMode = <crate::recipe::modes::SensorLogMode>::sse_decode(deserializer);
        let mut var_isRaw = <crate::recipe::modes::RecipeInputDomain>::sse_decode(deserializer);
        let mut var_colorSpace =
            <crate::color_science::working_space::OutputColorSpace>::sse_decode(deserializer);
        let mut var_negativeScanInversion = <bool>::sse_decode(deserializer);
        let mut var_negativeScanConfig = <Option<
            crate::color_science::darkroom_chemistry::neg_scan::NegativeScanConfig,
        >>::sse_decode(deserializer);
        let mut var_smartAwb = <bool>::sse_decode(deserializer);
        let mut var_temperature = <f32>::sse_decode(deserializer);
        let mut var_tint = <f32>::sse_decode(deserializer);
        let mut var_smartExposure = <bool>::sse_decode(deserializer);
        let mut var_exposureCompensation = <f32>::sse_decode(deserializer);
        let mut var_shadowLift = <f32>::sse_decode(deserializer);
        let mut var_highlightRolloff = <f32>::sse_decode(deserializer);
        let mut var_hdrIntensity = <f32>::sse_decode(deserializer);
        let mut var_localTonemapStrength = <f32>::sse_decode(deserializer);
        let mut var_denoiseLuma = <f32>::sse_decode(deserializer);
        let mut var_denoiseChroma = <f32>::sse_decode(deserializer);
        let mut var_sharpening = <f32>::sse_decode(deserializer);
        let mut var_captureSharpening = <f32>::sse_decode(deserializer);
        let mut var_defringeAmount = <f32>::sse_decode(deserializer);
        let mut var_moireSuppression = <f32>::sse_decode(deserializer);
        let mut var_chromaticAberrationAmount = <f32>::sse_decode(deserializer);
        let mut var_lensDistortionAmount = <f32>::sse_decode(deserializer);
        let mut var_lensDistortionK2 = <f32>::sse_decode(deserializer);
        let mut var_lensCorrection = <crate::recipe::LensCorrectionMode>::sse_decode(deserializer);
        let mut var_framingMask =
            <crate::optics::types::FramingAspectRatio>::sse_decode(deserializer);
        let mut var_framingMaskMode =
            <crate::optics::types::FramingMaskOpacity>::sse_decode(deserializer);
        let mut var_desqueezeRatio =
            <crate::optics::types::AnamorphicDesqueeze>::sse_decode(deserializer);
        let mut var_horizonRollDeg = <f32>::sse_decode(deserializer);
        let mut var_keystonePitch = <f32>::sse_decode(deserializer);
        let mut var_keystoneYaw = <f32>::sse_decode(deserializer);
        let mut var_peakingSensitivity = <f32>::sse_decode(deserializer);
        let mut var_peakingColor =
            <crate::recipe::modes::FocusPeakingColor>::sse_decode(deserializer);
        let mut var_overlays = <crate::recipe::MonitoringOverlays>::sse_decode(deserializer);
        let mut var_spotHeals =
            <Vec<crate::recipe::grading_extensions::SpotHealStroke>>::sse_decode(deserializer);
        let mut var_localLayers =
            <Vec<crate::recipe::local_layers::LocalAdjustmentLayer>>::sse_decode(deserializer);
        let mut var_colorSlices =
            <Vec<crate::recipe::grading_extensions::TargetedColorSlice>>::sse_decode(deserializer);
        return crate::recipe::edit_document::NegativeDevelopState {
            iso: var_iso,
            exposure_time_ns: var_exposureTimeNs,
            black_level: var_blackLevel,
            dpc_threshold: var_dpcThreshold,
            gic_threshold: var_gicThreshold,
            highlight_reconstruct: var_highlightReconstruct,
            lens_shading_r: var_lensShadingR,
            lens_shading_g: var_lensShadingG,
            lens_shading_b: var_lensShadingB,
            face_priority_weight: var_facePriorityWeight,
            time: var_time,
            log_mode: var_logMode,
            is_raw: var_isRaw,
            color_space: var_colorSpace,
            negative_scan_inversion: var_negativeScanInversion,
            negative_scan_config: var_negativeScanConfig,
            smart_awb: var_smartAwb,
            temperature: var_temperature,
            tint: var_tint,
            smart_exposure: var_smartExposure,
            exposure_compensation: var_exposureCompensation,
            shadow_lift: var_shadowLift,
            highlight_rolloff: var_highlightRolloff,
            hdr_intensity: var_hdrIntensity,
            local_tonemap_strength: var_localTonemapStrength,
            denoise_luma: var_denoiseLuma,
            denoise_chroma: var_denoiseChroma,
            sharpening: var_sharpening,
            capture_sharpening: var_captureSharpening,
            defringe_amount: var_defringeAmount,
            moire_suppression: var_moireSuppression,
            chromatic_aberration_amount: var_chromaticAberrationAmount,
            lens_distortion_amount: var_lensDistortionAmount,
            lens_distortion_k2: var_lensDistortionK2,
            lens_correction: var_lensCorrection,
            framing_mask: var_framingMask,
            framing_mask_mode: var_framingMaskMode,
            desqueeze_ratio: var_desqueezeRatio,
            horizon_roll_deg: var_horizonRollDeg,
            keystone_pitch: var_keystonePitch,
            keystone_yaw: var_keystoneYaw,
            peaking_sensitivity: var_peakingSensitivity,
            peaking_color: var_peakingColor,
            overlays: var_overlays,
            spot_heals: var_spotHeals,
            local_layers: var_localLayers,
            color_slices: var_colorSlices,
        };
    }
}

impl SseDecode for crate::color_science::spectral_emulsion::profiles::NegativeEmulsionProfile {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::color_science::spectral_emulsion::profiles::NegativeEmulsionProfile::BalancedColorNeg,
1 => crate::color_science::spectral_emulsion::profiles::NegativeEmulsionProfile::PortraitSoftNeg,
2 => crate::color_science::spectral_emulsion::profiles::NegativeEmulsionProfile::VividColorNeg,
3 => crate::color_science::spectral_emulsion::profiles::NegativeEmulsionProfile::TungstenCineNeg,
            _ => unreachable!("Invalid variant for NegativeEmulsionProfile: {}", inner),
        };
    }
}

impl SseDecode for crate::color_science::darkroom_chemistry::neg_scan::NegativeScanConfig {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_enabled = <bool>::sse_decode(deserializer);
        let mut var_dminRgb = <[f32; 3]>::sse_decode(deserializer);
        let mut var_densityOffset = <f32>::sse_decode(deserializer);
        let mut var_dMax = <f32>::sse_decode(deserializer);
        let mut var_paperGamma = <f32>::sse_decode(deserializer);
        let mut var_printExposure = <f32>::sse_decode(deserializer);
        let mut var_paperToe = <f32>::sse_decode(deserializer);
        let mut var_paperShoulder = <f32>::sse_decode(deserializer);
        return crate::color_science::darkroom_chemistry::neg_scan::NegativeScanConfig {
            enabled: var_enabled,
            dmin_rgb: var_dminRgb,
            density_offset: var_densityOffset,
            d_max: var_dMax,
            paper_gamma: var_paperGamma,
            print_exposure: var_printExposure,
            paper_toe: var_paperToe,
            paper_shoulder: var_paperShoulder,
        };
    }
}

impl SseDecode for Option<String> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        if (<bool>::sse_decode(deserializer)) {
            return Some(<String>::sse_decode(deserializer));
        } else {
            return None;
        }
    }
}

impl SseDecode for Option<crate::pipeline::dng::archival::ArchivalDngReport> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        if (<bool>::sse_decode(deserializer)) {
            return Some(
                <crate::pipeline::dng::archival::ArchivalDngReport>::sse_decode(deserializer),
            );
        } else {
            return None;
        }
    }
}

impl SseDecode for Option<crate::capture::exif_xmp::timestamp::CaptureTimestamp> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        if (<bool>::sse_decode(deserializer)) {
            return Some(
                <crate::capture::exif_xmp::timestamp::CaptureTimestamp>::sse_decode(deserializer),
            );
        } else {
            return None;
        }
    }
}

impl SseDecode for Option<crate::api::ssot_camera::CloseFocusHandoffResult> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        if (<bool>::sse_decode(deserializer)) {
            return Some(
                <crate::api::ssot_camera::CloseFocusHandoffResult>::sse_decode(deserializer),
            );
        } else {
            return None;
        }
    }
}

impl SseDecode for Option<crate::recipe::color_curves::ColorCurvesConfig> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        if (<bool>::sse_decode(deserializer)) {
            return Some(
                <crate::recipe::color_curves::ColorCurvesConfig>::sse_decode(deserializer),
            );
        } else {
            return None;
        }
    }
}

impl SseDecode for Option<f32> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        if (<bool>::sse_decode(deserializer)) {
            return Some(<f32>::sse_decode(deserializer));
        } else {
            return None;
        }
    }
}

impl SseDecode for Option<f64> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        if (<bool>::sse_decode(deserializer)) {
            return Some(<f64>::sse_decode(deserializer));
        } else {
            return None;
        }
    }
}

impl SseDecode for Option<crate::recipe::FilmRecipe> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        if (<bool>::sse_decode(deserializer)) {
            return Some(<crate::recipe::FilmRecipe>::sse_decode(deserializer));
        } else {
            return None;
        }
    }
}

impl SseDecode for Option<crate::presets::FilmStockId> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        if (<bool>::sse_decode(deserializer)) {
            return Some(<crate::presets::FilmStockId>::sse_decode(deserializer));
        } else {
            return None;
        }
    }
}

impl SseDecode for Option<crate::scopes::FrameScopes> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        if (<bool>::sse_decode(deserializer)) {
            return Some(<crate::scopes::FrameScopes>::sse_decode(deserializer));
        } else {
            return None;
        }
    }
}

impl SseDecode for Option<crate::api::lut_export::FrbLutExportQaSummary> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        if (<bool>::sse_decode(deserializer)) {
            return Some(<crate::api::lut_export::FrbLutExportQaSummary>::sse_decode(
                deserializer,
            ));
        } else {
            return None;
        }
    }
}

impl SseDecode for Option<crate::recipe::color_curves::FreeformSplineCurve> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        if (<bool>::sse_decode(deserializer)) {
            return Some(
                <crate::recipe::color_curves::FreeformSplineCurve>::sse_decode(deserializer),
            );
        } else {
            return None;
        }
    }
}

impl SseDecode for Option<crate::capture::gps::GpsCoordinates> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        if (<bool>::sse_decode(deserializer)) {
            return Some(<crate::capture::gps::GpsCoordinates>::sse_decode(
                deserializer,
            ));
        } else {
            return None;
        }
    }
}

impl SseDecode for Option<crate::recipe::optics_and_emulsion::GraduatedNdRecipe> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        if (<bool>::sse_decode(deserializer)) {
            return Some(
                <crate::recipe::optics_and_emulsion::GraduatedNdRecipe>::sse_decode(deserializer),
            );
        } else {
            return None;
        }
    }
}

impl SseDecode for Option<crate::capture::lens::LensRoute> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        if (<bool>::sse_decode(deserializer)) {
            return Some(<crate::capture::lens::LensRoute>::sse_decode(deserializer));
        } else {
            return None;
        }
    }
}

impl SseDecode for Option<crate::recipe::optics_and_emulsion::LocalLaplacianConfig> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        if (<bool>::sse_decode(deserializer)) {
            return Some(
                <crate::recipe::optics_and_emulsion::LocalLaplacianConfig>::sse_decode(
                    deserializer,
                ),
            );
        } else {
            return None;
        }
    }
}

impl SseDecode for Option<crate::color_science::darkroom_chemistry::neg_scan::NegativeScanConfig> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        if (<bool>::sse_decode(deserializer)) {
            return Some(<crate::color_science::darkroom_chemistry::neg_scan::NegativeScanConfig>::sse_decode(deserializer));
        } else {
            return None;
        }
    }
}

impl SseDecode for Option<crate::capture::finishing::PreviewExposureMatch> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        if (<bool>::sse_decode(deserializer)) {
            return Some(
                <crate::capture::finishing::PreviewExposureMatch>::sse_decode(deserializer),
            );
        } else {
            return None;
        }
    }
}

impl SseDecode for Option<crate::capture::qr::QrScanDetection> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        if (<bool>::sse_decode(deserializer)) {
            return Some(<crate::capture::qr::QrScanDetection>::sse_decode(
                deserializer,
            ));
        } else {
            return None;
        }
    }
}

impl SseDecode for Option<crate::api::RawMetadataInfo> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        if (<bool>::sse_decode(deserializer)) {
            return Some(<crate::api::RawMetadataInfo>::sse_decode(deserializer));
        } else {
            return None;
        }
    }
}

impl SseDecode for Option<crate::color_science::spectral_filter::SpectralCustomFilter> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        if (<bool>::sse_decode(deserializer)) {
            return Some(
                <crate::color_science::spectral_filter::SpectralCustomFilter>::sse_decode(
                    deserializer,
                ),
            );
        } else {
            return None;
        }
    }
}

impl SseDecode for Option<crate::color_science::spectral_emulsion::SpectralEnlargerConfig> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        if (<bool>::sse_decode(deserializer)) {
            return Some(
                <crate::color_science::spectral_emulsion::SpectralEnlargerConfig>::sse_decode(
                    deserializer,
                ),
            );
        } else {
            return None;
        }
    }
}

impl SseDecode for Option<u32> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        if (<bool>::sse_decode(deserializer)) {
            return Some(<u32>::sse_decode(deserializer));
        } else {
            return None;
        }
    }
}

impl SseDecode for Option<u64> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        if (<bool>::sse_decode(deserializer)) {
            return Some(<u64>::sse_decode(deserializer));
        } else {
            return None;
        }
    }
}

impl SseDecode for Option<[f32; 8]> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        if (<bool>::sse_decode(deserializer)) {
            return Some(<[f32; 8]>::sse_decode(deserializer));
        } else {
            return None;
        }
    }
}

impl SseDecode for Option<Vec<u8>> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        if (<bool>::sse_decode(deserializer)) {
            return Some(<Vec<u8>>::sse_decode(deserializer));
        } else {
            return None;
        }
    }
}

impl SseDecode for crate::color_science::diffusion_psf::OpticalMistProfile {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::color_science::diffusion_psf::OpticalMistProfile::ClassicMist,
            1 => crate::color_science::diffusion_psf::OpticalMistProfile::SoftMicro,
            2 => crate::color_science::diffusion_psf::OpticalMistProfile::WarmHalo,
            3 => crate::color_science::diffusion_psf::OpticalMistProfile::AtmosphericBloom,
            _ => unreachable!("Invalid variant for OpticalMistProfile: {}", inner),
        };
    }
}

impl SseDecode for crate::color_science::working_space::OutputColorSpace {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::color_science::working_space::OutputColorSpace::Srgb,
            1 => crate::color_science::working_space::OutputColorSpace::DisplayP3,
            _ => unreachable!("Invalid variant for OutputColorSpace: {}", inner),
        };
    }
}

impl SseDecode for crate::capture::finishing::OutputResolution {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::capture::finishing::OutputResolution::Native,
            1 => crate::capture::finishing::OutputResolution::Mp24,
            2 => crate::capture::finishing::OutputResolution::Mp16,
            3 => crate::capture::finishing::OutputResolution::Mp12,
            _ => unreachable!("Invalid variant for OutputResolution: {}", inner),
        };
    }
}

impl SseDecode for crate::capture::header_inspect::ParsedPhotoExifInfo {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_make = <Option<String>>::sse_decode(deserializer);
        let mut var_model = <Option<String>>::sse_decode(deserializer);
        let mut var_lensModel = <Option<String>>::sse_decode(deserializer);
        let mut var_apertureFNumber = <Option<f64>>::sse_decode(deserializer);
        let mut var_iso = <Option<u32>>::sse_decode(deserializer);
        let mut var_shutterSpeedS = <Option<f64>>::sse_decode(deserializer);
        let mut var_focalLengthMm = <Option<f64>>::sse_decode(deserializer);
        let mut var_focalLength35MmEquiv = <Option<f64>>::sse_decode(deserializer);
        let mut var_effectiveFocalLengthMm = <Option<f64>>::sse_decode(deserializer);
        let mut var_captureTimestamp = <Option<
            crate::capture::exif_xmp::timestamp::CaptureTimestamp,
        >>::sse_decode(deserializer);
        let mut var_gps = <Option<crate::capture::gps::GpsCoordinates>>::sse_decode(deserializer);
        return crate::capture::header_inspect::ParsedPhotoExifInfo {
            make: var_make,
            model: var_model,
            lens_model: var_lensModel,
            aperture_f_number: var_apertureFNumber,
            iso: var_iso,
            shutter_speed_s: var_shutterSpeedS,
            focal_length_mm: var_focalLengthMm,
            focal_length_35mm_equiv: var_focalLength35MmEquiv,
            effective_focal_length_mm: var_effectiveFocalLengthMm,
            capture_timestamp: var_captureTimestamp,
            gps: var_gps,
        };
    }
}

impl SseDecode for crate::api::ssot_recipe::edit_doc_api::PhotoAutoSolveOutcome {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_document =
            <crate::api::ssot_recipe::edit_doc_api::FrbPhotoEditDocument>::sse_decode(deserializer);
        let mut var_compiledRecipe = <crate::recipe::FilmRecipe>::sse_decode(deserializer);
        let mut var_result =
            <crate::recipe::edit_document::auto_solve::AutoSolveResult>::sse_decode(deserializer);
        return crate::api::ssot_recipe::edit_doc_api::PhotoAutoSolveOutcome {
            document: var_document,
            compiled_recipe: var_compiledRecipe,
            result: var_result,
        };
    }
}

impl SseDecode for crate::color_science::photo_encoder::PhotoDeliveryFormat {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::color_science::photo_encoder::PhotoDeliveryFormat::Jpeg,
            1 => crate::color_science::photo_encoder::PhotoDeliveryFormat::Webp,
            2 => crate::color_science::photo_encoder::PhotoDeliveryFormat::Jxl,
            _ => unreachable!("Invalid variant for PhotoDeliveryFormat: {}", inner),
        };
    }
}

impl SseDecode for crate::capture::photo_frame::PhotoFrameSpec {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_style =
            <crate::capture::photo_frame::PhotoFrameStyle>::sse_decode(deserializer);
        let mut var_filmSimulation = <String>::sse_decode(deserializer);
        let mut var_stockCode = <String>::sse_decode(deserializer);
        let mut var_focalLengthMm = <f32>::sse_decode(deserializer);
        let mut var_apertureFNumber = <f32>::sse_decode(deserializer);
        let mut var_shutterSpeedS = <f64>::sse_decode(deserializer);
        let mut var_iso = <u32>::sse_decode(deserializer);
        let mut var_captionLabel = <String>::sse_decode(deserializer);
        let mut var_showFilmSimulation = <bool>::sse_decode(deserializer);
        let mut var_showExposureMetadata = <bool>::sse_decode(deserializer);
        let mut var_showCaptionLabel = <bool>::sse_decode(deserializer);
        return crate::capture::photo_frame::PhotoFrameSpec {
            style: var_style,
            film_simulation: var_filmSimulation,
            stock_code: var_stockCode,
            focal_length_mm: var_focalLengthMm,
            aperture_f_number: var_apertureFNumber,
            shutter_speed_s: var_shutterSpeedS,
            iso: var_iso,
            caption_label: var_captionLabel,
            show_film_simulation: var_showFilmSimulation,
            show_exposure_metadata: var_showExposureMetadata,
            show_caption_label: var_showCaptionLabel,
        };
    }
}

impl SseDecode for crate::capture::photo_frame::PhotoFrameStyle {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::capture::photo_frame::PhotoFrameStyle::None,
            1 => crate::capture::photo_frame::PhotoFrameStyle::GalleryWhite,
            2 => crate::capture::photo_frame::PhotoFrameStyle::ObsidianMatte,
            3 => crate::capture::photo_frame::PhotoFrameStyle::InstantCaption,
            4 => crate::capture::photo_frame::PhotoFrameStyle::FilmRebate35mm,
            _ => unreachable!("Invalid variant for PhotoFrameStyle: {}", inner),
        };
    }
}

impl SseDecode for crate::api::capture::metadata_edit::PhotoMetadataRestampRequest {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_make = <String>::sse_decode(deserializer);
        let mut var_model = <String>::sse_decode(deserializer);
        let mut var_lensModel = <String>::sse_decode(deserializer);
        let mut var_shutterSpeedS = <f64>::sse_decode(deserializer);
        let mut var_iso = <u32>::sse_decode(deserializer);
        let mut var_focalLengthMm = <f32>::sse_decode(deserializer);
        let mut var_focalLength35MmEquiv = <u16>::sse_decode(deserializer);
        let mut var_apertureFNumber = <Option<f64>>::sse_decode(deserializer);
        let mut var_captureTimestamp = <Option<
            crate::capture::exif_xmp::timestamp::CaptureTimestamp,
        >>::sse_decode(deserializer);
        let mut var_gps = <Option<crate::capture::gps::GpsCoordinates>>::sse_decode(deserializer);
        let mut var_userCaption = <Option<String>>::sse_decode(deserializer);
        let mut var_recipe = <crate::recipe::FilmRecipe>::sse_decode(deserializer);
        let mut var_stockId = <Option<crate::presets::FilmStockId>>::sse_decode(deserializer);
        return crate::api::capture::metadata_edit::PhotoMetadataRestampRequest {
            make: var_make,
            model: var_model,
            lens_model: var_lensModel,
            shutter_speed_s: var_shutterSpeedS,
            iso: var_iso,
            focal_length_mm: var_focalLengthMm,
            focal_length_35mm_equiv: var_focalLength35MmEquiv,
            aperture_f_number: var_apertureFNumber,
            capture_timestamp: var_captureTimestamp,
            gps: var_gps,
            user_caption: var_userCaption,
            recipe: var_recipe,
            stock_id: var_stockId,
        };
    }
}
