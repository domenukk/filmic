// Section: dart2rust

use super::*;

impl SseDecode for String {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <Vec<u8>>::sse_decode(deserializer);
        return String::from_utf8(inner).unwrap();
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

impl SseDecode for i32 {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        deserializer.cursor.read_i32::<NativeEndian>().unwrap()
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

pub(super) fn pde_ffi_dispatcher_primary_impl(
    func_id: i32,
    port: flutter_rust_bridge::for_generated::MessagePort,
    ptr: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len: i32,
    data_len: i32,
) {
    // Codec=Pde (Serialization + dispatch), see doc to use other codecs
    match func_id {
        _ => unreachable!(),
    }
}

pub(super) fn pde_ffi_dispatcher_sync_impl(
    func_id: i32,
    ptr: flutter_rust_bridge::for_generated::PlatformGeneralizedUint8ListPtr,
    rust_vec_len: i32,
    data_len: i32,
) -> flutter_rust_bridge::for_generated::WireSyncRust2DartSse {
    // Codec=Pde (Serialization + dispatch), see doc to use other codecs
    match func_id {
        1 => wire__crate__api__calculate_frame_awb_impl(ptr, rust_vec_len, data_len),
        2 => wire__crate__api__compute_live_scopes_impl(ptr, rust_vec_len, data_len),
        3 => wire__crate__api__decode_recipe_deep_link_impl(ptr, rust_vec_len, data_len),
        4 => wire__crate__api__deserialize_recipe_from_json_impl(ptr, rust_vec_len, data_len),
        5 => wire__crate__api__develop_bayer_raw_bytes_impl(ptr, rust_vec_len, data_len),
        6 => wire__crate__api__develop_dng_bytes_impl(ptr, rust_vec_len, data_len),
        7 => wire__crate__api__develop_encoded_image_bytes_impl(ptr, rust_vec_len, data_len),
        8 => wire__crate__api__develop_rgb_image_impl(ptr, rust_vec_len, data_len),
        9 => wire__crate__api__encode_recipe_deep_link_impl(ptr, rust_vec_len, data_len),
        10 => wire__crate__api__evaluate_recipe_tone_curves_impl(ptr, rust_vec_len, data_len),
        11 => wire__crate__api__export_synthetic_raw_dng_impl(ptr, rust_vec_len, data_len),
        12 => wire__crate__api__filmic_engine_info_impl(ptr, rust_vec_len, data_len),
        13 => wire__crate__api__get_active_engine_recipe_impl(ptr, rust_vec_len, data_len),
        14 => wire__crate__api__get_default_recipe_impl(ptr, rust_vec_len, data_len),
        15 => wire__crate__api__get_film_stock_presets_impl(ptr, rust_vec_len, data_len),
        16 => wire__crate__api__get_preset_by_id_impl(ptr, rust_vec_len, data_len),
        17 => wire__crate__api__inspect_raw_dng_bytes_impl(ptr, rust_vec_len, data_len),
        18 => wire__crate__api__merge_and_develop_burst_raw_impl(ptr, rust_vec_len, data_len),
        19 => wire__crate__api__parse_custom_cube_lut_impl(ptr, rust_vec_len, data_len),
        20 => wire__crate__api__render_live_viewfinder_frame_impl(ptr, rust_vec_len, data_len),
        21 => wire__crate__api__sanitize_recipe_impl(ptr, rust_vec_len, data_len),
        22 => wire__crate__api__serialize_recipe_to_json_impl(ptr, rust_vec_len, data_len),
        23 => wire__crate__api__set_active_engine_recipe_impl(ptr, rust_vec_len, data_len),
        _ => unreachable!(),
    }
}
