use super::*;

// Section: dart2rust

impl SseDecode for String {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <Vec<u8>>::sse_decode(deserializer);
        return String::from_utf8(inner).unwrap();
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
            _ => unreachable!("Invalid variant for AspectFrame: {}", inner),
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

impl SseDecode for bool {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        deserializer.cursor.read_u8().unwrap() != 0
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
        return crate::capture::finishing::CaptureFinishing {
            framing: var_framing,
            orientation: var_orientation,
            output: var_output,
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

impl SseDecode for crate::presets::CustomLutSummary {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_title = <String>::sse_decode(deserializer);
        let mut var_dimension = <u32>::sse_decode(deserializer);
        let mut var_latticePoints = <u32>::sse_decode(deserializer);
        let mut var_domainMin = <Vec<f32>>::sse_decode(deserializer);
        let mut var_domainMax = <Vec<f32>>::sse_decode(deserializer);
        return crate::presets::CustomLutSummary {
            title: var_title,
            dimension: var_dimension,
            lattice_points: var_latticePoints,
            domain_min: var_domainMin,
            domain_max: var_domainMax,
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
        return crate::api::capture::DevelopedCaptureFile {
            output_jpeg_path: var_outputJpegPath,
            output_dng_path: var_outputDngPath,
            preview_jpeg_bytes: var_previewJpegBytes,
            ungraded_preview_jpeg_bytes: var_ungradedPreviewJpegBytes,
            tier: var_tier,
            plan: var_plan,
            manifest: var_manifest,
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
        return crate::api::manifest::DevelopedFrameManifest {
            format_version: var_formatVersion,
            width: var_width,
            height: var_height,
            execution_backend: var_executionBackend,
            processing_time_ms: var_processingTimeMs,
            scopes: var_scopes,
            raw_metadata: var_rawMetadata,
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

impl SseDecode for f32 {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        deserializer.cursor.read_f32::<NativeEndian>().unwrap()
    }
}

impl SseDecode for crate::roll_character::FilmExpiry {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::roll_character::FilmExpiry::Fresh,
            1 => crate::roll_character::FilmExpiry::Expired5y,
            2 => crate::roll_character::FilmExpiry::Expired15y,
            3 => crate::roll_character::FilmExpiry::Expired30y,
            _ => unreachable!("Invalid variant for FilmExpiry: {}", inner),
        };
    }
}

impl SseDecode for crate::recipe::FilmRecipe {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_smartAwb = <bool>::sse_decode(deserializer);
        let mut var_temperature = <f32>::sse_decode(deserializer);
        let mut var_tint = <f32>::sse_decode(deserializer);
        let mut var_smartExposure = <bool>::sse_decode(deserializer);
        let mut var_shadowLift = <f32>::sse_decode(deserializer);
        let mut var_highlightRolloff = <f32>::sse_decode(deserializer);
        let mut var_saturation = <f32>::sse_decode(deserializer);
        let mut var_contrast = <f32>::sse_decode(deserializer);
        let mut var_clarity = <f32>::sse_decode(deserializer);
        let mut var_sharpening = <f32>::sse_decode(deserializer);
        let mut var_denoiseChroma = <f32>::sse_decode(deserializer);
        let mut var_denoiseLuma = <f32>::sse_decode(deserializer);
        let mut var_facePriorityWeight = <f32>::sse_decode(deserializer);
        let mut var_vignetteAmount = <f32>::sse_decode(deserializer);
        let mut var_hdrIntensity = <f32>::sse_decode(deserializer);
        let mut var_curvesMidpoint = <f32>::sse_decode(deserializer);
        let mut var_lightLeakIntensity = <f32>::sse_decode(deserializer);
        let mut var_halationAmount = <f32>::sse_decode(deserializer);
        let mut var_grainAmount = <f32>::sse_decode(deserializer);
        let mut var_grainRoughness = <f32>::sse_decode(deserializer);
        let mut var_grainColorCorrelation = <f32>::sse_decode(deserializer);
        let mut var_chromaticAberrationAmount = <f32>::sse_decode(deserializer);
        let mut var_lensDistortionAmount = <f32>::sse_decode(deserializer);
        let mut var_iso = <u32>::sse_decode(deserializer);
        let mut var_exposureTimeNs = <u64>::sse_decode(deserializer);
        let mut var_exposureCompensation = <f32>::sse_decode(deserializer);
        let mut var_filmStock = <String>::sse_decode(deserializer);
        let mut var_colorMatrix = <Vec<f32>>::sse_decode(deserializer);
        let mut var_name = <String>::sse_decode(deserializer);
        let mut var_author = <String>::sse_decode(deserializer);
        let mut var_description = <String>::sse_decode(deserializer);
        let mut var_peakingSensitivity = <f32>::sse_decode(deserializer);
        let mut var_peakingColor = <i32>::sse_decode(deserializer);
        let mut var_zebraStripesEnabled = <bool>::sse_decode(deserializer);
        let mut var_falseColorEnabled = <bool>::sse_decode(deserializer);
        let mut var_waveformEnabled = <bool>::sse_decode(deserializer);
        let mut var_curvesToeR = <f32>::sse_decode(deserializer);
        let mut var_curvesToeG = <f32>::sse_decode(deserializer);
        let mut var_curvesToeB = <f32>::sse_decode(deserializer);
        let mut var_curvesShoulderR = <f32>::sse_decode(deserializer);
        let mut var_curvesShoulderG = <f32>::sse_decode(deserializer);
        let mut var_curvesShoulderB = <f32>::sse_decode(deserializer);
        let mut var_hslSatReds = <f32>::sse_decode(deserializer);
        let mut var_hslSatOranges = <f32>::sse_decode(deserializer);
        let mut var_hslSatYellows = <f32>::sse_decode(deserializer);
        let mut var_hslSatGreens = <f32>::sse_decode(deserializer);
        let mut var_hslSatCyans = <f32>::sse_decode(deserializer);
        let mut var_hslSatBlues = <f32>::sse_decode(deserializer);
        let mut var_hslSatPurples = <f32>::sse_decode(deserializer);
        let mut var_hslSatMagentas = <f32>::sse_decode(deserializer);
        let mut var_hslLumReds = <f32>::sse_decode(deserializer);
        let mut var_hslLumOranges = <f32>::sse_decode(deserializer);
        let mut var_hslLumYellows = <f32>::sse_decode(deserializer);
        let mut var_hslLumGreens = <f32>::sse_decode(deserializer);
        let mut var_hslLumCyans = <f32>::sse_decode(deserializer);
        let mut var_hslLumBlues = <f32>::sse_decode(deserializer);
        let mut var_hslLumPurples = <f32>::sse_decode(deserializer);
        let mut var_hslLumMagentas = <f32>::sse_decode(deserializer);
        let mut var_splitShadowHue = <f32>::sse_decode(deserializer);
        let mut var_splitShadowSaturation = <f32>::sse_decode(deserializer);
        let mut var_splitHighlightHue = <f32>::sse_decode(deserializer);
        let mut var_splitHighlightSaturation = <f32>::sse_decode(deserializer);
        let mut var_splitBalance = <f32>::sse_decode(deserializer);
        let mut var_time = <f32>::sse_decode(deserializer);
        let mut var_logMode = <i32>::sse_decode(deserializer);
        let mut var_tonemapMode = <i32>::sse_decode(deserializer);
        let mut var_blackLevel = <f32>::sse_decode(deserializer);
        let mut var_isRaw = <i32>::sse_decode(deserializer);
        let mut var_colorSpace = <String>::sse_decode(deserializer);
        let mut var_dpcThreshold = <f32>::sse_decode(deserializer);
        let mut var_gicThreshold = <f32>::sse_decode(deserializer);
        let mut var_lensShadingR = <f32>::sse_decode(deserializer);
        let mut var_lensShadingG = <f32>::sse_decode(deserializer);
        let mut var_lensShadingB = <f32>::sse_decode(deserializer);
        let mut var_localTonemapStrength = <f32>::sse_decode(deserializer);
        let mut var_monoContrastFilter =
            <crate::recipe::MonoContrastFilter>::sse_decode(deserializer);
        return crate::recipe::FilmRecipe {
            smart_awb: var_smartAwb,
            temperature: var_temperature,
            tint: var_tint,
            smart_exposure: var_smartExposure,
            shadow_lift: var_shadowLift,
            highlight_rolloff: var_highlightRolloff,
            saturation: var_saturation,
            contrast: var_contrast,
            clarity: var_clarity,
            sharpening: var_sharpening,
            denoise_chroma: var_denoiseChroma,
            denoise_luma: var_denoiseLuma,
            face_priority_weight: var_facePriorityWeight,
            vignette_amount: var_vignetteAmount,
            hdr_intensity: var_hdrIntensity,
            curves_midpoint: var_curvesMidpoint,
            light_leak_intensity: var_lightLeakIntensity,
            halation_amount: var_halationAmount,
            grain_amount: var_grainAmount,
            grain_roughness: var_grainRoughness,
            grain_color_correlation: var_grainColorCorrelation,
            chromatic_aberration_amount: var_chromaticAberrationAmount,
            lens_distortion_amount: var_lensDistortionAmount,
            iso: var_iso,
            exposure_time_ns: var_exposureTimeNs,
            exposure_compensation: var_exposureCompensation,
            film_stock: var_filmStock,
            color_matrix: var_colorMatrix,
            name: var_name,
            author: var_author,
            description: var_description,
            peaking_sensitivity: var_peakingSensitivity,
            peaking_color: var_peakingColor,
            zebra_stripes_enabled: var_zebraStripesEnabled,
            false_color_enabled: var_falseColorEnabled,
            waveform_enabled: var_waveformEnabled,
            curves_toe_r: var_curvesToeR,
            curves_toe_g: var_curvesToeG,
            curves_toe_b: var_curvesToeB,
            curves_shoulder_r: var_curvesShoulderR,
            curves_shoulder_g: var_curvesShoulderG,
            curves_shoulder_b: var_curvesShoulderB,
            hsl_sat_reds: var_hslSatReds,
            hsl_sat_oranges: var_hslSatOranges,
            hsl_sat_yellows: var_hslSatYellows,
            hsl_sat_greens: var_hslSatGreens,
            hsl_sat_cyans: var_hslSatCyans,
            hsl_sat_blues: var_hslSatBlues,
            hsl_sat_purples: var_hslSatPurples,
            hsl_sat_magentas: var_hslSatMagentas,
            hsl_lum_reds: var_hslLumReds,
            hsl_lum_oranges: var_hslLumOranges,
            hsl_lum_yellows: var_hslLumYellows,
            hsl_lum_greens: var_hslLumGreens,
            hsl_lum_cyans: var_hslLumCyans,
            hsl_lum_blues: var_hslLumBlues,
            hsl_lum_purples: var_hslLumPurples,
            hsl_lum_magentas: var_hslLumMagentas,
            split_shadow_hue: var_splitShadowHue,
            split_shadow_saturation: var_splitShadowSaturation,
            split_highlight_hue: var_splitHighlightHue,
            split_highlight_saturation: var_splitHighlightSaturation,
            split_balance: var_splitBalance,
            time: var_time,
            log_mode: var_logMode,
            tonemap_mode: var_tonemapMode,
            black_level: var_blackLevel,
            is_raw: var_isRaw,
            color_space: var_colorSpace,
            dpc_threshold: var_dpcThreshold,
            gic_threshold: var_gicThreshold,
            lens_shading_r: var_lensShadingR,
            lens_shading_g: var_lensShadingG,
            lens_shading_b: var_lensShadingB,
            local_tonemap_strength: var_localTonemapStrength,
            mono_contrast_filter: var_monoContrastFilter,
        };
    }
}

impl SseDecode for crate::presets::FilmStockCategory {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::presets::FilmStockCategory::StandardNeutral,
            1 => crate::presets::FilmStockCategory::ColorNegative,
            2 => crate::presets::FilmStockCategory::SlideChrome,
            3 => crate::presets::FilmStockCategory::BlackAndWhite,
            4 => crate::presets::FilmStockCategory::InstantPrint,
            5 => crate::presets::FilmStockCategory::CinemaTungsten,
            _ => unreachable!("Invalid variant for FilmStockCategory: {}", inner),
        };
    }
}

impl SseDecode for crate::presets::FilmStockId {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::presets::FilmStockId::Standard,
            1 => crate::presets::FilmStockId::FadedNewsprint,
            2 => crate::presets::FilmStockId::SundayMorning,
            3 => crate::presets::FilmStockId::IronAndSilver,
            4 => crate::presets::FilmStockId::NostalgicSun,
            5 => crate::presets::FilmStockId::Vivid400,
            6 => crate::presets::FilmStockId::Golden200,
            7 => crate::presets::FilmStockId::ClassicBw,
            8 => crate::presets::FilmStockId::Kodachrome64,
            9 => crate::presets::FilmStockId::Cinestill800T,
            _ => unreachable!("Invalid variant for FilmStockId: {}", inner),
        };
    }
}

impl SseDecode for crate::presets::FilmStockPreset {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_id = <crate::presets::FilmStockId>::sse_decode(deserializer);
        let mut var_slug = <String>::sse_decode(deserializer);
        let mut var_name = <String>::sse_decode(deserializer);
        let mut var_code = <String>::sse_decode(deserializer);
        let mut var_tagline = <String>::sse_decode(deserializer);
        let mut var_category = <crate::presets::FilmStockCategory>::sse_decode(deserializer);
        let mut var_isoNative = <u32>::sse_decode(deserializer);
        let mut var_characteristicSummary = <String>::sse_decode(deserializer);
        let mut var_accentHex = <u32>::sse_decode(deserializer);
        let mut var_lutAssetName = <Option<String>>::sse_decode(deserializer);
        let mut var_recipe = <crate::recipe::FilmRecipe>::sse_decode(deserializer);
        return crate::presets::FilmStockPreset {
            id: var_id,
            slug: var_slug,
            name: var_name,
            code: var_code,
            tagline: var_tagline,
            category: var_category,
            iso_native: var_isoNative,
            characteristic_summary: var_characteristicSummary,
            accent_hex: var_accentHex,
            lut_asset_name: var_lutAssetName,
            recipe: var_recipe,
        };
    }
}

impl SseDecode for crate::capture::finishing::FinishingPlan {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_storedSize = <crate::capture::transform::PixelSize>::sse_decode(deserializer);
        let mut var_displayCrop = <crate::capture::transform::PixelRect>::sse_decode(deserializer);
        let mut var_sensorCrop = <crate::capture::transform::PixelRect>::sse_decode(deserializer);
        let mut var_orientation =
            <crate::capture::transform::TiffOrientation>::sse_decode(deserializer);
        let mut var_outputSize = <crate::capture::transform::PixelSize>::sse_decode(deserializer);
        let mut var_previewSize = <crate::capture::transform::PixelSize>::sse_decode(deserializer);
        return crate::capture::finishing::FinishingPlan {
            stored_size: var_storedSize,
            display_crop: var_displayCrop,
            sensor_crop: var_sensorCrop,
            orientation: var_orientation,
            output_size: var_outputSize,
            preview_size: var_previewSize,
        };
    }
}

impl SseDecode for crate::scopes::FrameScopes {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_lumaHistogram = <Vec<u32>>::sse_decode(deserializer);
        let mut var_redHistogram = <Vec<u32>>::sse_decode(deserializer);
        let mut var_greenHistogram = <Vec<u32>>::sse_decode(deserializer);
        let mut var_blueHistogram = <Vec<u32>>::sse_decode(deserializer);
        let mut var_waveformColumns =
            <Vec<crate::scopes::WaveformColumn>>::sse_decode(deserializer);
        let mut var_shadowClippingRatio = <f32>::sse_decode(deserializer);
        let mut var_highlightClippingRatio = <f32>::sse_decode(deserializer);
        let mut var_meanLumaIre = <f32>::sse_decode(deserializer);
        let mut var_dynamicRangeStops = <f32>::sse_decode(deserializer);
        let mut var_focusSharpnessScore = <f32>::sse_decode(deserializer);
        let mut var_estimatedTemperatureK = <f32>::sse_decode(deserializer);
        let mut var_estimatedTint = <f32>::sse_decode(deserializer);
        return crate::scopes::FrameScopes {
            luma_histogram: var_lumaHistogram,
            red_histogram: var_redHistogram,
            green_histogram: var_greenHistogram,
            blue_histogram: var_blueHistogram,
            waveform_columns: var_waveformColumns,
            shadow_clipping_ratio: var_shadowClippingRatio,
            highlight_clipping_ratio: var_highlightClippingRatio,
            mean_luma_ire: var_meanLumaIre,
            dynamic_range_stops: var_dynamicRangeStops,
            focus_sharpness_score: var_focusSharpnessScore,
            estimated_temperature_k: var_estimatedTemperatureK,
            estimated_tint: var_estimatedTint,
        };
    }
}

impl SseDecode for crate::capture::finishing::FramingSpec {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_cropFactor = <f32>::sse_decode(deserializer);
        let mut var_aspect = <crate::capture::finishing::AspectFrame>::sse_decode(deserializer);
        return crate::capture::finishing::FramingSpec {
            crop_factor: var_cropFactor,
            aspect: var_aspect,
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

impl SseDecode for i32 {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        deserializer.cursor.read_i32::<NativeEndian>().unwrap()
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
        let mut ans_ = vec![];
        for idx_ in 0..len_ {
            ans_.push(<String>::sse_decode(deserializer));
        }
        return ans_;
    }
}

impl SseDecode for Vec<crate::presets::FilmStockPreset> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = vec![];
        for idx_ in 0..len_ {
            ans_.push(<crate::presets::FilmStockPreset>::sse_decode(deserializer));
        }
        return ans_;
    }
}

impl SseDecode for Vec<Vec<u8>> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = vec![];
        for idx_ in 0..len_ {
            ans_.push(<Vec<u8>>::sse_decode(deserializer));
        }
        return ans_;
    }
}

impl SseDecode for Vec<crate::capture::lens::PhysicalCamera> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = vec![];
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
        let mut ans_ = vec![];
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
        let mut ans_ = vec![];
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
        let mut ans_ = vec![];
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
        let mut ans_ = vec![];
        for idx_ in 0..len_ {
            ans_.push(<u8>::sse_decode(deserializer));
        }
        return ans_;
    }
}

impl SseDecode for Vec<crate::scopes::WaveformColumn> {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut len_ = <i32>::sse_decode(deserializer);
        let mut ans_ = vec![];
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
