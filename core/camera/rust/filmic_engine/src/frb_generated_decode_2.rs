use super::*;

impl SseDecode for [f32; 8] {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <Vec<f32>>::sse_decode(deserializer);
        return flutter_rust_bridge::for_generated::from_vec_to_array(inner);
    }
}

impl SseDecode for f64 {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        deserializer.cursor.read_f64::<NativeEndian>().unwrap()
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

impl SseDecode for crate::presets::FilmFormatGauge {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::presets::FilmFormatGauge::StockDefault,
            1 => crate::presets::FilmFormatGauge::Super8,
            2 => crate::presets::FilmFormatGauge::HalfFrame18x24,
            3 => crate::presets::FilmFormatGauge::FullFrame35mm,
            4 => crate::presets::FilmFormatGauge::Medium6x45,
            5 => crate::presets::FilmFormatGauge::Medium6x7,
            6 => crate::presets::FilmFormatGauge::Large4x5,
            _ => unreachable!("Invalid variant for FilmFormatGauge: {}", inner),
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
        let mut var_filmStock = <Option<crate::presets::FilmStockId>>::sse_decode(deserializer);
        let mut var_colorMatrix = <Vec<f32>>::sse_decode(deserializer);
        let mut var_name = <String>::sse_decode(deserializer);
        let mut var_author = <String>::sse_decode(deserializer);
        let mut var_description = <String>::sse_decode(deserializer);
        let mut var_peakingSensitivity = <f32>::sse_decode(deserializer);
        let mut var_peakingColor =
            <crate::recipe::modes::FocusPeakingColor>::sse_decode(deserializer);
        let mut var_overlays = <crate::recipe::MonitoringOverlays>::sse_decode(deserializer);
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
        let mut var_logMode = <crate::recipe::modes::SensorLogMode>::sse_decode(deserializer);
        let mut var_tonemapMode = <crate::recipe::modes::TonemapMode>::sse_decode(deserializer);
        let mut var_blackLevel = <f32>::sse_decode(deserializer);
        let mut var_isRaw = <crate::recipe::modes::RecipeInputDomain>::sse_decode(deserializer);
        let mut var_colorSpace =
            <crate::color_science::working_space::OutputColorSpace>::sse_decode(deserializer);
        let mut var_dpcThreshold = <f32>::sse_decode(deserializer);
        let mut var_gicThreshold = <f32>::sse_decode(deserializer);
        let mut var_lensShadingR = <f32>::sse_decode(deserializer);
        let mut var_lensShadingG = <f32>::sse_decode(deserializer);
        let mut var_lensShadingB = <f32>::sse_decode(deserializer);
        let mut var_localTonemapStrength = <f32>::sse_decode(deserializer);
        let mut var_monoContrastFilter =
            <crate::recipe::MonoContrastFilter>::sse_decode(deserializer);
        let mut var_flareAnamorphicStreak = <f32>::sse_decode(deserializer);
        let mut var_flareStreakTint =
            <crate::optics::types::AnamorphicCoating>::sse_decode(deserializer);
        let mut var_flareGhostIntensity = <f32>::sse_decode(deserializer);
        let mut var_spectralDispersionAmount = <f32>::sse_decode(deserializer);
        let mut var_apertureBlades =
            <crate::optics::types::ApertureBladeCount>::sse_decode(deserializer);
        let mut var_lensDistortionK2 = <f32>::sse_decode(deserializer);
        let mut var_desqueezeRatio =
            <crate::optics::types::AnamorphicDesqueeze>::sse_decode(deserializer);
        let mut var_framingMask =
            <crate::optics::types::FramingAspectRatio>::sse_decode(deserializer);
        let mut var_framingMaskMode =
            <crate::optics::types::FramingMaskOpacity>::sse_decode(deserializer);
        let mut var_darkroomToner =
            <crate::color_science::toning::DarkroomToner>::sse_decode(deserializer);
        let mut var_tonerIntensity = <f32>::sse_decode(deserializer);
        let mut var_tonerBalance = <f32>::sse_decode(deserializer);
        let mut var_hdGamma = <f32>::sse_decode(deserializer);
        let mut var_hdToe = <f32>::sse_decode(deserializer);
        let mut var_hdShoulder = <f32>::sse_decode(deserializer);
        let mut var_crossProcessMode =
            <crate::color_science::cross_processing::CrossProcessMode>::sse_decode(deserializer);
        let mut var_solarizationMode =
            <crate::color_science::solarization::SolarizationMode>::sse_decode(deserializer);
        let mut var_solarizationIntensity = <f32>::sse_decode(deserializer);
        let mut var_solarizationThreshold = <f32>::sse_decode(deserializer);
        let mut var_bleachBypassMode =
            <crate::color_science::bleach_bypass::BleachBypassMode>::sse_decode(deserializer);
        let mut var_bleachBypassIntensity = <f32>::sse_decode(deserializer);
        let mut var_infraredMode =
            <crate::color_science::infrared::InfraredMode>::sse_decode(deserializer);
        let mut var_infraredIntensity = <f32>::sse_decode(deserializer);
        let mut var_hslHueRed = <f32>::sse_decode(deserializer);
        let mut var_hslHueOrange = <f32>::sse_decode(deserializer);
        let mut var_hslHueYellow = <f32>::sse_decode(deserializer);
        let mut var_hslHueGreen = <f32>::sse_decode(deserializer);
        let mut var_hslHueAqua = <f32>::sse_decode(deserializer);
        let mut var_hslHueBlue = <f32>::sse_decode(deserializer);
        let mut var_hslHuePurple = <f32>::sse_decode(deserializer);
        let mut var_hslHueMagenta = <f32>::sse_decode(deserializer);
        let mut var_filmFormatGauge = <crate::presets::FilmFormatGauge>::sse_decode(deserializer);
        let mut var_captureSharpening = <f32>::sse_decode(deserializer);
        let mut var_dirCouplerStrength = <f32>::sse_decode(deserializer);
        let mut var_negativeScanInversion = <bool>::sse_decode(deserializer);
        let mut var_horizonRollDeg = <f32>::sse_decode(deserializer);
        let mut var_keystonePitch = <f32>::sse_decode(deserializer);
        let mut var_keystoneYaw = <f32>::sse_decode(deserializer);
        let mut var_defaultExposureEv = <f32>::sse_decode(deserializer);
        let mut var_awbShiftKelvin = <f32>::sse_decode(deserializer);
        let mut var_awbShiftTint = <f32>::sse_decode(deserializer);
        let mut var_defringeAmount = <f32>::sse_decode(deserializer);
        let mut var_moireSuppression = <f32>::sse_decode(deserializer);
        let mut var_diffusionAmount = <f32>::sse_decode(deserializer);
        let mut var_dehazeAmount = <f32>::sse_decode(deserializer);
        let mut var_hdrHeadroom = <f32>::sse_decode(deserializer);
        let mut var_lensCorrection = <crate::recipe::LensCorrectionMode>::sse_decode(deserializer);
        let mut var_stockIntensity = <f32>::sse_decode(deserializer);
        let mut var_colorBalanceThreeWay =
            <crate::recipe::grading_extensions::ColorBalanceThreeWay>::sse_decode(deserializer);
        let mut var_colorSlices =
            <Vec<crate::recipe::grading_extensions::TargetedColorSlice>>::sse_decode(deserializer);
        let mut var_spotHeals =
            <Vec<crate::recipe::grading_extensions::SpotHealStroke>>::sse_decode(deserializer);
        let mut var_localLayers =
            <Vec<crate::recipe::local_layers::LocalAdjustmentLayer>>::sse_decode(deserializer);
        let mut var_opticalMistProfile =
            <crate::color_science::diffusion_psf::OpticalMistProfile>::sse_decode(deserializer);
        let mut var_opticalMistStrength = <f32>::sse_decode(deserializer);
        let mut var_opticalMistScale = <f32>::sse_decode(deserializer);
        let mut var_opticalMistWarmth = <f32>::sse_decode(deserializer);
        let mut var_spectralGlassFilter =
            <crate::color_science::spectral_filter::SpectralGlassFilter>::sse_decode(deserializer);
        let mut var_spectralCustomFilter = <Option<
            crate::color_science::spectral_filter::SpectralCustomFilter,
        >>::sse_decode(deserializer);
        let mut var_negativeScanConfig = <Option<
            crate::color_science::darkroom_chemistry::neg_scan::NegativeScanConfig,
        >>::sse_decode(deserializer);
        let mut var_dirCouplerMode =
            <crate::color_science::darkroom_chemistry::DirCouplerMode>::sse_decode(deserializer);
        let mut var_spectralEmulsionMode =
            <crate::color_science::spectral_emulsion::SpectralEmulsionMode>::sse_decode(
                deserializer,
            );
        let mut var_spectralEnlargerConfig = <Option<
            crate::color_science::spectral_emulsion::SpectralEnlargerConfig,
        >>::sse_decode(deserializer);
        let mut var_halationBounces = <u32>::sse_decode(deserializer);
        let mut var_halationEnergyConserving =
            <crate::recipe::optics_and_emulsion::HalationResponseMode>::sse_decode(deserializer);
        let mut var_halationHighlightBoost = <f32>::sse_decode(deserializer);
        let mut var_colorCurves =
            <Option<crate::recipe::color_curves::ColorCurvesConfig>>::sse_decode(deserializer);
        let mut var_gamutWarningSpace =
            <crate::recipe::color_curves::GamutWarningSpace>::sse_decode(deserializer);
        let mut var_channelIsolationMode =
            <crate::recipe::color_curves::ChannelIsolationMode>::sse_decode(deserializer);
        let mut var_dehazeMode =
            <crate::recipe::optics_and_emulsion::DehazeMode>::sse_decode(deserializer);
        let mut var_graduatedNd =
            <Option<crate::recipe::optics_and_emulsion::GraduatedNdRecipe>>::sse_decode(
                deserializer,
            );
        let mut var_localContrastMode =
            <crate::recipe::optics_and_emulsion::LocalContrastMode>::sse_decode(deserializer);
        let mut var_localLaplacianConfig = <Option<
            crate::recipe::optics_and_emulsion::LocalLaplacianConfig,
        >>::sse_decode(deserializer);
        let mut var_highlightReconstruct =
            <crate::recipe::optics_and_emulsion::HighlightReconstructConfig>::sse_decode(
                deserializer,
            );
        let mut var_vignetteMidpoint = <f32>::sse_decode(deserializer);
        let mut var_vignetteFeather = <f32>::sse_decode(deserializer);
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
            overlays: var_overlays,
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
            flare_anamorphic_streak: var_flareAnamorphicStreak,
            flare_streak_tint: var_flareStreakTint,
            flare_ghost_intensity: var_flareGhostIntensity,
            spectral_dispersion_amount: var_spectralDispersionAmount,
            aperture_blades: var_apertureBlades,
            lens_distortion_k2: var_lensDistortionK2,
            desqueeze_ratio: var_desqueezeRatio,
            framing_mask: var_framingMask,
            framing_mask_mode: var_framingMaskMode,
            darkroom_toner: var_darkroomToner,
            toner_intensity: var_tonerIntensity,
            toner_balance: var_tonerBalance,
            hd_gamma: var_hdGamma,
            hd_toe: var_hdToe,
            hd_shoulder: var_hdShoulder,
            cross_process_mode: var_crossProcessMode,
            solarization_mode: var_solarizationMode,
            solarization_intensity: var_solarizationIntensity,
            solarization_threshold: var_solarizationThreshold,
            bleach_bypass_mode: var_bleachBypassMode,
            bleach_bypass_intensity: var_bleachBypassIntensity,
            infrared_mode: var_infraredMode,
            infrared_intensity: var_infraredIntensity,
            hsl_hue_red: var_hslHueRed,
            hsl_hue_orange: var_hslHueOrange,
            hsl_hue_yellow: var_hslHueYellow,
            hsl_hue_green: var_hslHueGreen,
            hsl_hue_aqua: var_hslHueAqua,
            hsl_hue_blue: var_hslHueBlue,
            hsl_hue_purple: var_hslHuePurple,
            hsl_hue_magenta: var_hslHueMagenta,
            film_format_gauge: var_filmFormatGauge,
            capture_sharpening: var_captureSharpening,
            dir_coupler_strength: var_dirCouplerStrength,
            negative_scan_inversion: var_negativeScanInversion,
            horizon_roll_deg: var_horizonRollDeg,
            keystone_pitch: var_keystonePitch,
            keystone_yaw: var_keystoneYaw,
            default_exposure_ev: var_defaultExposureEv,
            awb_shift_kelvin: var_awbShiftKelvin,
            awb_shift_tint: var_awbShiftTint,
            defringe_amount: var_defringeAmount,
            moire_suppression: var_moireSuppression,
            diffusion_amount: var_diffusionAmount,
            dehaze_amount: var_dehazeAmount,
            hdr_headroom: var_hdrHeadroom,
            lens_correction: var_lensCorrection,
            stock_intensity: var_stockIntensity,
            color_balance_three_way: var_colorBalanceThreeWay,
            color_slices: var_colorSlices,
            spot_heals: var_spotHeals,
            local_layers: var_localLayers,
            optical_mist_profile: var_opticalMistProfile,
            optical_mist_strength: var_opticalMistStrength,
            optical_mist_scale: var_opticalMistScale,
            optical_mist_warmth: var_opticalMistWarmth,
            spectral_glass_filter: var_spectralGlassFilter,
            spectral_custom_filter: var_spectralCustomFilter,
            negative_scan_config: var_negativeScanConfig,
            dir_coupler_mode: var_dirCouplerMode,
            spectral_emulsion_mode: var_spectralEmulsionMode,
            spectral_enlarger_config: var_spectralEnlargerConfig,
            halation_bounces: var_halationBounces,
            halation_energy_conserving: var_halationEnergyConserving,
            halation_highlight_boost: var_halationHighlightBoost,
            color_curves: var_colorCurves,
            gamut_warning_space: var_gamutWarningSpace,
            channel_isolation_mode: var_channelIsolationMode,
            dehaze_mode: var_dehazeMode,
            graduated_nd: var_graduatedNd,
            local_contrast_mode: var_localContrastMode,
            local_laplacian_config: var_localLaplacianConfig,
            highlight_reconstruct: var_highlightReconstruct,
            vignette_midpoint: var_vignetteMidpoint,
            vignette_feather: var_vignetteFeather,
        };
    }
}

impl SseDecode for crate::recipe::edit_document::FilmSimLook {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_name = <String>::sse_decode(deserializer);
        let mut var_author = <String>::sse_decode(deserializer);
        let mut var_description = <String>::sse_decode(deserializer);
        let mut var_filmStock = <Option<crate::presets::FilmStockId>>::sse_decode(deserializer);
        let mut var_stockIntensity = <f32>::sse_decode(deserializer);
        let mut var_colorMatrix = <Vec<f32>>::sse_decode(deserializer);
        let mut var_tonemapMode = <crate::recipe::modes::TonemapMode>::sse_decode(deserializer);
        let mut var_hdrHeadroom = <f32>::sse_decode(deserializer);
        let mut var_dirCouplerStrength = <f32>::sse_decode(deserializer);
        let mut var_dirCouplerMode =
            <crate::color_science::darkroom_chemistry::DirCouplerMode>::sse_decode(deserializer);
        let mut var_spectralEmulsionMode =
            <crate::color_science::spectral_emulsion::SpectralEmulsionMode>::sse_decode(
                deserializer,
            );
        let mut var_spectralEnlargerConfig = <Option<
            crate::color_science::spectral_emulsion::SpectralEnlargerConfig,
        >>::sse_decode(deserializer);
        let mut var_spectralCustomFilter = <Option<
            crate::color_science::spectral_filter::SpectralCustomFilter,
        >>::sse_decode(deserializer);
        let mut var_defaultExposureEv = <f32>::sse_decode(deserializer);
        let mut var_awbShiftKelvin = <f32>::sse_decode(deserializer);
        let mut var_awbShiftTint = <f32>::sse_decode(deserializer);
        let mut var_contrast = <f32>::sse_decode(deserializer);
        let mut var_curvesMidpoint = <f32>::sse_decode(deserializer);
        let mut var_hdGamma = <f32>::sse_decode(deserializer);
        let mut var_hdToe = <f32>::sse_decode(deserializer);
        let mut var_hdShoulder = <f32>::sse_decode(deserializer);
        let mut var_curvesToeR = <f32>::sse_decode(deserializer);
        let mut var_curvesToeG = <f32>::sse_decode(deserializer);
        let mut var_curvesToeB = <f32>::sse_decode(deserializer);
        let mut var_curvesShoulderR = <f32>::sse_decode(deserializer);
        let mut var_curvesShoulderG = <f32>::sse_decode(deserializer);
        let mut var_curvesShoulderB = <f32>::sse_decode(deserializer);
        let mut var_saturation = <f32>::sse_decode(deserializer);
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
        let mut var_hslHueRed = <f32>::sse_decode(deserializer);
        let mut var_hslHueOrange = <f32>::sse_decode(deserializer);
        let mut var_hslHueYellow = <f32>::sse_decode(deserializer);
        let mut var_hslHueGreen = <f32>::sse_decode(deserializer);
        let mut var_hslHueAqua = <f32>::sse_decode(deserializer);
        let mut var_hslHueBlue = <f32>::sse_decode(deserializer);
        let mut var_hslHuePurple = <f32>::sse_decode(deserializer);
        let mut var_hslHueMagenta = <f32>::sse_decode(deserializer);
        let mut var_splitShadowHue = <f32>::sse_decode(deserializer);
        let mut var_splitShadowSaturation = <f32>::sse_decode(deserializer);
        let mut var_splitHighlightHue = <f32>::sse_decode(deserializer);
        let mut var_splitHighlightSaturation = <f32>::sse_decode(deserializer);
        let mut var_splitBalance = <f32>::sse_decode(deserializer);
        let mut var_colorBalanceThreeWay =
            <crate::recipe::grading_extensions::ColorBalanceThreeWay>::sse_decode(deserializer);
        let mut var_baseFilmFormatGauge =
            <crate::presets::FilmFormatGauge>::sse_decode(deserializer);
        let mut var_baseGrainAmount = <f32>::sse_decode(deserializer);
        let mut var_baseGrainRoughness = <f32>::sse_decode(deserializer);
        let mut var_baseGrainColorCorrelation = <f32>::sse_decode(deserializer);
        let mut var_baseHalationAmount = <f32>::sse_decode(deserializer);
        let mut var_baseHalationBounces = <u32>::sse_decode(deserializer);
        let mut var_baseHalationEnergyConserving =
            <crate::recipe::optics_and_emulsion::HalationResponseMode>::sse_decode(deserializer);
        let mut var_baseHalationHighlightBoost = <f32>::sse_decode(deserializer);
        let mut var_baseOpticalMistProfile =
            <crate::color_science::diffusion_psf::OpticalMistProfile>::sse_decode(deserializer);
        let mut var_baseOpticalMistStrength = <f32>::sse_decode(deserializer);
        let mut var_baseOpticalMistScale = <f32>::sse_decode(deserializer);
        let mut var_baseOpticalMistWarmth = <f32>::sse_decode(deserializer);
        let mut var_baseDiffusionAmount = <f32>::sse_decode(deserializer);
        let mut var_baseSpectralGlassFilter =
            <crate::color_science::spectral_filter::SpectralGlassFilter>::sse_decode(deserializer);
        let mut var_baseMonoContrastFilter =
            <crate::recipe::MonoContrastFilter>::sse_decode(deserializer);
        let mut var_baseInfraredMode =
            <crate::color_science::infrared::InfraredMode>::sse_decode(deserializer);
        let mut var_baseInfraredIntensity = <f32>::sse_decode(deserializer);
        let mut var_baseLightLeakIntensity = <f32>::sse_decode(deserializer);
        let mut var_baseVignetteAmount = <f32>::sse_decode(deserializer);
        let mut var_baseVignetteMidpoint = <f32>::sse_decode(deserializer);
        let mut var_baseVignetteFeather = <f32>::sse_decode(deserializer);
        let mut var_baseFlareAnamorphicStreak = <f32>::sse_decode(deserializer);
        let mut var_baseFlareStreakTint =
            <crate::optics::types::AnamorphicCoating>::sse_decode(deserializer);
        let mut var_baseFlareGhostIntensity = <f32>::sse_decode(deserializer);
        let mut var_baseSpectralDispersionAmount = <f32>::sse_decode(deserializer);
        let mut var_baseApertureBlades =
            <crate::optics::types::ApertureBladeCount>::sse_decode(deserializer);
        let mut var_baseClarity = <f32>::sse_decode(deserializer);
        let mut var_baseDehazeAmount = <f32>::sse_decode(deserializer);
        let mut var_baseCrossProcessMode =
            <crate::color_science::cross_processing::CrossProcessMode>::sse_decode(deserializer);
        let mut var_baseBleachBypassMode =
            <crate::color_science::bleach_bypass::BleachBypassMode>::sse_decode(deserializer);
        let mut var_baseBleachBypassIntensity = <f32>::sse_decode(deserializer);
        let mut var_baseDarkroomToner =
            <crate::color_science::toning::DarkroomToner>::sse_decode(deserializer);
        let mut var_baseTonerIntensity = <f32>::sse_decode(deserializer);
        let mut var_baseTonerBalance = <f32>::sse_decode(deserializer);
        let mut var_baseSolarizationMode =
            <crate::color_science::solarization::SolarizationMode>::sse_decode(deserializer);
        let mut var_baseSolarizationIntensity = <f32>::sse_decode(deserializer);
        let mut var_baseSolarizationThreshold = <f32>::sse_decode(deserializer);
        return crate::recipe::edit_document::FilmSimLook {
            name: var_name,
            author: var_author,
            description: var_description,
            film_stock: var_filmStock,
            stock_intensity: var_stockIntensity,
            color_matrix: var_colorMatrix,
            tonemap_mode: var_tonemapMode,
            hdr_headroom: var_hdrHeadroom,
            dir_coupler_strength: var_dirCouplerStrength,
            dir_coupler_mode: var_dirCouplerMode,
            spectral_emulsion_mode: var_spectralEmulsionMode,
            spectral_enlarger_config: var_spectralEnlargerConfig,
            spectral_custom_filter: var_spectralCustomFilter,
            default_exposure_ev: var_defaultExposureEv,
            awb_shift_kelvin: var_awbShiftKelvin,
            awb_shift_tint: var_awbShiftTint,
            contrast: var_contrast,
            curves_midpoint: var_curvesMidpoint,
            hd_gamma: var_hdGamma,
            hd_toe: var_hdToe,
            hd_shoulder: var_hdShoulder,
            curves_toe_r: var_curvesToeR,
            curves_toe_g: var_curvesToeG,
            curves_toe_b: var_curvesToeB,
            curves_shoulder_r: var_curvesShoulderR,
            curves_shoulder_g: var_curvesShoulderG,
            curves_shoulder_b: var_curvesShoulderB,
            saturation: var_saturation,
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
            hsl_hue_red: var_hslHueRed,
            hsl_hue_orange: var_hslHueOrange,
            hsl_hue_yellow: var_hslHueYellow,
            hsl_hue_green: var_hslHueGreen,
            hsl_hue_aqua: var_hslHueAqua,
            hsl_hue_blue: var_hslHueBlue,
            hsl_hue_purple: var_hslHuePurple,
            hsl_hue_magenta: var_hslHueMagenta,
            split_shadow_hue: var_splitShadowHue,
            split_shadow_saturation: var_splitShadowSaturation,
            split_highlight_hue: var_splitHighlightHue,
            split_highlight_saturation: var_splitHighlightSaturation,
            split_balance: var_splitBalance,
            color_balance_three_way: var_colorBalanceThreeWay,
            base_film_format_gauge: var_baseFilmFormatGauge,
            base_grain_amount: var_baseGrainAmount,
            base_grain_roughness: var_baseGrainRoughness,
            base_grain_color_correlation: var_baseGrainColorCorrelation,
            base_halation_amount: var_baseHalationAmount,
            base_halation_bounces: var_baseHalationBounces,
            base_halation_energy_conserving: var_baseHalationEnergyConserving,
            base_halation_highlight_boost: var_baseHalationHighlightBoost,
            base_optical_mist_profile: var_baseOpticalMistProfile,
            base_optical_mist_strength: var_baseOpticalMistStrength,
            base_optical_mist_scale: var_baseOpticalMistScale,
            base_optical_mist_warmth: var_baseOpticalMistWarmth,
            base_diffusion_amount: var_baseDiffusionAmount,
            base_spectral_glass_filter: var_baseSpectralGlassFilter,
            base_mono_contrast_filter: var_baseMonoContrastFilter,
            base_infrared_mode: var_baseInfraredMode,
            base_infrared_intensity: var_baseInfraredIntensity,
            base_light_leak_intensity: var_baseLightLeakIntensity,
            base_vignette_amount: var_baseVignetteAmount,
            base_vignette_midpoint: var_baseVignetteMidpoint,
            base_vignette_feather: var_baseVignetteFeather,
            base_flare_anamorphic_streak: var_baseFlareAnamorphicStreak,
            base_flare_streak_tint: var_baseFlareStreakTint,
            base_flare_ghost_intensity: var_baseFlareGhostIntensity,
            base_spectral_dispersion_amount: var_baseSpectralDispersionAmount,
            base_aperture_blades: var_baseApertureBlades,
            base_clarity: var_baseClarity,
            base_dehaze_amount: var_baseDehazeAmount,
            base_cross_process_mode: var_baseCrossProcessMode,
            base_bleach_bypass_mode: var_baseBleachBypassMode,
            base_bleach_bypass_intensity: var_baseBleachBypassIntensity,
            base_darkroom_toner: var_baseDarkroomToner,
            base_toner_intensity: var_baseTonerIntensity,
            base_toner_balance: var_baseTonerBalance,
            base_solarization_mode: var_baseSolarizationMode,
            base_solarization_intensity: var_baseSolarizationIntensity,
            base_solarization_threshold: var_baseSolarizationThreshold,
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
            6 => crate::presets::FilmStockCategory::CompactDigital,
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
            8 => crate::presets::FilmStockId::Chrome64,
            9 => crate::presets::FilmStockId::Tungsten800T,
            10 => crate::presets::FilmStockId::CompactCcd,
            11 => crate::presets::FilmStockId::StreetNeg,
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

impl SseDecode for crate::recipe::edit_document::modifiers::FilmicDocumentFormat {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::recipe::edit_document::modifiers::FilmicDocumentFormat::RecipeV1,
            1 => crate::recipe::edit_document::modifiers::FilmicDocumentFormat::EditDocV2,
            2 => crate::recipe::edit_document::modifiers::FilmicDocumentFormat::FilterStackV1,
            _ => unreachable!("Invalid variant for FilmicDocumentFormat: {}", inner),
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

impl SseDecode for crate::recipe::modes::FocusPeakingColor {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::recipe::modes::FocusPeakingColor::Red,
            1 => crate::recipe::modes::FocusPeakingColor::Green,
            2 => crate::recipe::modes::FocusPeakingColor::Blue,
            3 => crate::recipe::modes::FocusPeakingColor::Yellow,
            _ => unreachable!("Invalid variant for FocusPeakingColor: {}", inner),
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
        let mut var_vectorscopeBins = <Vec<f32>>::sse_decode(deserializer);
        let mut var_rgbParadeBins = <Vec<f32>>::sse_decode(deserializer);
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
            vectorscope_bins: var_vectorscopeBins,
            rgb_parade_bins: var_rgbParadeBins,
        };
    }
}

impl SseDecode for crate::optics::types::FramingAspectRatio {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::optics::types::FramingAspectRatio::OpenGate,
            1 => crate::optics::types::FramingAspectRatio::Ratio16x9,
            2 => crate::optics::types::FramingAspectRatio::Ratio1_85x1,
            3 => crate::optics::types::FramingAspectRatio::Ratio2_35x1,
            4 => crate::optics::types::FramingAspectRatio::Ratio2_39x1,
            5 => crate::optics::types::FramingAspectRatio::Ratio2_76x1,
            6 => crate::optics::types::FramingAspectRatio::Ratio1_66x1,
            7 => crate::optics::types::FramingAspectRatio::Ratio1_375x1,
            8 => crate::optics::types::FramingAspectRatio::Ratio1x1,
            9 => crate::optics::types::FramingAspectRatio::Ratio4x5,
            10 => crate::optics::types::FramingAspectRatio::Ratio65x24,
            11 => crate::optics::types::FramingAspectRatio::Ratio3x2,
            12 => crate::optics::types::FramingAspectRatio::Ratio4x3,
            _ => unreachable!("Invalid variant for FramingAspectRatio: {}", inner),
        };
    }
}

impl SseDecode for crate::optics::types::FramingMaskOpacity {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::optics::types::FramingMaskOpacity::Solid100,
            1 => crate::optics::types::FramingMaskOpacity::Matte75,
            2 => crate::optics::types::FramingMaskOpacity::Matte50,
            3 => crate::optics::types::FramingMaskOpacity::LinesOnly,
            _ => unreachable!("Invalid variant for FramingMaskOpacity: {}", inner),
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

impl SseDecode for crate::api::ssot_recipe::FrbInteractiveLodKind {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::api::ssot_recipe::FrbInteractiveLodKind::Full,
            1 => crate::api::ssot_recipe::FrbInteractiveLodKind::Scrubbing,
            _ => unreachable!("Invalid variant for FrbInteractiveLodKind: {}", inner),
        };
    }
}

impl SseDecode for crate::api::ssot_recipe::FrbInteractiveLodMode {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_kind =
            <crate::api::ssot_recipe::FrbInteractiveLodKind>::sse_decode(deserializer);
        let mut var_scrubbingDivisor = <u32>::sse_decode(deserializer);
        return crate::api::ssot_recipe::FrbInteractiveLodMode {
            kind: var_kind,
            scrubbing_divisor: var_scrubbingDivisor,
        };
    }
}

impl SseDecode for crate::api::lut_export::FrbLutExportArtifact {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_relativePath = <String>::sse_decode(deserializer);
        let mut var_bytes = <Vec<u8>>::sse_decode(deserializer);
        return crate::api::lut_export::FrbLutExportArtifact {
            relative_path: var_relativePath,
            bytes: var_bytes,
        };
    }
}

impl SseDecode for crate::api::lut_export::FrbLutExportFormat {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut inner = <i32>::sse_decode(deserializer);
        return match inner {
            0 => crate::api::lut_export::FrbLutExportFormat::Cube,
            1 => crate::api::lut_export::FrbLutExportFormat::Autodesk3dl,
            2 => crate::api::lut_export::FrbLutExportFormat::HaldPng16,
            3 => crate::api::lut_export::FrbLutExportFormat::OcioV2Single,
            4 => crate::api::lut_export::FrbLutExportFormat::CubeSplitNegPrint,
            5 => crate::api::lut_export::FrbLutExportFormat::OcioV2SplitNegPrint,
            _ => unreachable!("Invalid variant for FrbLutExportFormat: {}", inner),
        };
    }
}

impl SseDecode for crate::api::lut_export::FrbLutExportQaSummary {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_dimension = <u32>::sse_decode(deserializer);
        let mut var_negativeJacobianCells = <u32>::sse_decode(deserializer);
        let mut var_neutralReversals = <u32>::sse_decode(deserializer);
        let mut var_maxSecondDiff = <f32>::sse_decode(deserializer);
        let mut var_meanDeltaE00 = <f32>::sse_decode(deserializer);
        let mut var_p99DeltaE00 = <f32>::sse_decode(deserializer);
        let mut var_maxDeltaE00 = <f32>::sse_decode(deserializer);
        let mut var_lowSplitDimensionWarning = <bool>::sse_decode(deserializer);
        return crate::api::lut_export::FrbLutExportQaSummary {
            dimension: var_dimension,
            negative_jacobian_cells: var_negativeJacobianCells,
            neutral_reversals: var_neutralReversals,
            max_second_diff: var_maxSecondDiff,
            mean_delta_e00: var_meanDeltaE00,
            p99_delta_e00: var_p99DeltaE00,
            max_delta_e00: var_maxDeltaE00,
            low_split_dimension_warning: var_lowSplitDimensionWarning,
        };
    }
}

impl SseDecode for crate::api::lut_export::FrbLutExportRequest {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_recipe = <crate::recipe::FilmRecipe>::sse_decode(deserializer);
        let mut var_stockId = <Option<crate::presets::FilmStockId>>::sse_decode(deserializer);
        let mut var_title = <String>::sse_decode(deserializer);
        let mut var_fileStem = <String>::sse_decode(deserializer);
        let mut var_format = <crate::api::lut_export::FrbLutExportFormat>::sse_decode(deserializer);
        let mut var_inputSpace =
            <crate::color_science::aces_cct::LutInputSpace>::sse_decode(deserializer);
        let mut var_outputSpace =
            <crate::color_science::working_space::OutputColorSpace>::sse_decode(deserializer);
        let mut var_dimension = <u32>::sse_decode(deserializer);
        let mut var_haldLevel = <u8>::sse_decode(deserializer);
        let mut var_headerProfile =
            <crate::color_science::aces_cct::LutHeaderProfile>::sse_decode(deserializer);
        let mut var_sdrHeadroomStops = <Option<f32>>::sse_decode(deserializer);
        let mut var_runQa = <bool>::sse_decode(deserializer);
        return crate::api::lut_export::FrbLutExportRequest {
            recipe: var_recipe,
            stock_id: var_stockId,
            title: var_title,
            file_stem: var_fileStem,
            format: var_format,
            input_space: var_inputSpace,
            output_space: var_outputSpace,
            dimension: var_dimension,
            hald_level: var_haldLevel,
            header_profile: var_headerProfile,
            sdr_headroom_stops: var_sdrHeadroomStops,
            run_qa: var_runQa,
        };
    }
}

impl SseDecode for crate::api::lut_export::FrbLutExportResult {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_artifacts =
            <Vec<crate::api::lut_export::FrbLutExportArtifact>>::sse_decode(deserializer);
        let mut var_qa =
            <Option<crate::api::lut_export::FrbLutExportQaSummary>>::sse_decode(deserializer);
        let mut var_summary = <String>::sse_decode(deserializer);
        return crate::api::lut_export::FrbLutExportResult {
            artifacts: var_artifacts,
            qa: var_qa,
            summary: var_summary,
        };
    }
}

impl SseDecode for crate::api::ssot_recipe::edit_doc_api::FrbPhotoEditDocument {
    // Codec=Sse (Serialization based), see doc to use other codecs
    fn sse_decode(deserializer: &mut flutter_rust_bridge::for_generated::SseDeserializer) -> Self {
        let mut var_format =
            <crate::recipe::edit_document::modifiers::FilmicDocumentFormat>::sse_decode(
                deserializer,
            );
        let mut var_fileExtension = <String>::sse_decode(deserializer);
        let mut var_nextModifierId = <u64>::sse_decode(deserializer);
        let mut var_negative =
            <crate::recipe::edit_document::NegativeDevelopState>::sse_decode(deserializer);
        let mut var_stock = <crate::recipe::edit_document::FilmSimLook>::sse_decode(deserializer);
        let mut var_modifiers =
            <Vec<crate::api::ssot_recipe::edit_doc_api::FrbRecipeModifier>>::sse_decode(
                deserializer,
            );
        let mut var_colorCurves =
            <Option<crate::recipe::color_curves::ColorCurvesConfig>>::sse_decode(deserializer);
        let mut var_gamutWarningSpace =
            <crate::recipe::color_curves::GamutWarningSpace>::sse_decode(deserializer);
        let mut var_channelIsolationMode =
            <crate::recipe::color_curves::ChannelIsolationMode>::sse_decode(deserializer);
        let mut var_dehazeMode =
            <crate::recipe::optics_and_emulsion::DehazeMode>::sse_decode(deserializer);
        let mut var_graduatedNd =
            <Option<crate::recipe::optics_and_emulsion::GraduatedNdRecipe>>::sse_decode(
                deserializer,
            );
        let mut var_localContrastMode =
            <crate::recipe::optics_and_emulsion::LocalContrastMode>::sse_decode(deserializer);
        let mut var_localLaplacianConfig = <Option<
            crate::recipe::optics_and_emulsion::LocalLaplacianConfig,
        >>::sse_decode(deserializer);
        return crate::api::ssot_recipe::edit_doc_api::FrbPhotoEditDocument {
            format: var_format,
            file_extension: var_fileExtension,
            next_modifier_id: var_nextModifierId,
            negative: var_negative,
            stock: var_stock,
            modifiers: var_modifiers,
            color_curves: var_colorCurves,
            gamut_warning_space: var_gamutWarningSpace,
            channel_isolation_mode: var_channelIsolationMode,
            dehaze_mode: var_dehazeMode,
            graduated_nd: var_graduatedNd,
            local_contrast_mode: var_localContrastMode,
            local_laplacian_config: var_localLaplacianConfig,
        };
    }
}
