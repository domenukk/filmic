// GENERATED PART FILE - DO NOT EDIT
// ignore_for_file: unused_import, unused_element, unnecessary_import, duplicate_ignore, invalid_use_of_internal_member, annotate_overrides, non_constant_identifier_names, curly_braces_in_flow_control_structures, prefer_const_literals_to_create_immutables, unused_field

part of 'frb_generated.dart';

abstract class RustLibApiImplSse2 extends RustLibApiImplSse
    implements RustLibApi {
  RustLibApiImplSse2({
    required super.handler,
    required super.wire,
    required super.generalizedFrbRustBinding,
    required super.portManager,
  });

  @protected
  DevelopedPhotoResult sse_decode_developed_photo_result(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_width = sse_decode_u_32(deserializer);
    var var_height = sse_decode_u_32(deserializer);
    var var_jpegBytes = sse_decode_list_prim_u_8_strict(deserializer);
    var var_previewBmpBytes = sse_decode_list_prim_u_8_strict(deserializer);
    var var_ungradedBmpBytes = sse_decode_list_prim_u_8_strict(deserializer);
    var var_dngBytes = sse_decode_opt_list_prim_u_8_strict(deserializer);
    var var_scopes = sse_decode_frame_scopes(deserializer);
    var var_executionBackend = sse_decode_String(deserializer);
    var var_processingTimeMs = sse_decode_f_32(deserializer);
    return DevelopedPhotoResult(
        width: var_width,
        height: var_height,
        jpegBytes: var_jpegBytes,
        previewBmpBytes: var_previewBmpBytes,
        ungradedBmpBytes: var_ungradedBmpBytes,
        dngBytes: var_dngBytes,
        scopes: var_scopes,
        executionBackend: var_executionBackend,
        processingTimeMs: var_processingTimeMs);
  }

  @protected
  DirCouplerMode sse_decode_dir_coupler_mode(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return DirCouplerMode.values[inner];
  }

  @protected
  DngPreviewSessionInfo sse_decode_dng_preview_session_info(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_sessionId = sse_decode_u_64(deserializer);
    var var_width = sse_decode_u_32(deserializer);
    var var_height = sse_decode_u_32(deserializer);
    var var_orientationDegrees = sse_decode_u_32(deserializer);
    return DngPreviewSessionInfo(
        sessionId: var_sessionId,
        width: var_width,
        height: var_height,
        orientationDegrees: var_orientationDegrees);
  }

  @protected
  EncodedImageHeaderInfo sse_decode_encoded_image_header_info(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_ext = sse_decode_String(deserializer);
    var var_originalSuffix = sse_decode_String(deserializer);
    var var_mimeType = sse_decode_String(deserializer);
    var var_width = sse_decode_u_32(deserializer);
    var var_height = sse_decode_u_32(deserializer);
    var var_isJpeg = sse_decode_bool(deserializer);
    return EncodedImageHeaderInfo(
        ext: var_ext,
        originalSuffix: var_originalSuffix,
        mimeType: var_mimeType,
        width: var_width,
        height: var_height,
        isJpeg: var_isJpeg);
  }

  @protected
  EngineStatusInfo sse_decode_engine_status_info(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_engineVersion = sse_decode_String(deserializer);
    var var_activeBackend = sse_decode_String(deserializer);
    var var_gpuAccelerated = sse_decode_bool(deserializer);
    var var_compiledKernelCount = sse_decode_u_32(deserializer);
    var var_filmStockCount = sse_decode_u_32(deserializer);
    var var_embeddedLutCount = sse_decode_u_32(deserializer);
    return EngineStatusInfo(
        engineVersion: var_engineVersion,
        activeBackend: var_activeBackend,
        gpuAccelerated: var_gpuAccelerated,
        compiledKernelCount: var_compiledKernelCount,
        filmStockCount: var_filmStockCount,
        embeddedLutCount: var_embeddedLutCount);
  }

  @protected
  ExposureControlMode sse_decode_exposure_control_mode(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return ExposureControlMode.values[inner];
  }

  @protected
  ExtractedPhotoLook sse_decode_extracted_photo_look(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_recipe = sse_decode_film_recipe(deserializer);
    var var_cubeLutText = sse_decode_String(deserializer);
    var var_shadowSwatchHex = sse_decode_String(deserializer);
    var var_midtoneSwatchHex = sse_decode_String(deserializer);
    var var_highlightSwatchHex = sse_decode_String(deserializer);
    var var_paletteHexes = sse_decode_list_String(deserializer);
    var var_summary = sse_decode_String(deserializer);
    var var_estimatedContrast = sse_decode_f_32(deserializer);
    var var_estimatedSaturation = sse_decode_f_32(deserializer);
    var var_estimatedGrain = sse_decode_f_32(deserializer);
    return ExtractedPhotoLook(
        recipe: var_recipe,
        cubeLutText: var_cubeLutText,
        shadowSwatchHex: var_shadowSwatchHex,
        midtoneSwatchHex: var_midtoneSwatchHex,
        highlightSwatchHex: var_highlightSwatchHex,
        paletteHexes: var_paletteHexes,
        summary: var_summary,
        estimatedContrast: var_estimatedContrast,
        estimatedSaturation: var_estimatedSaturation,
        estimatedGrain: var_estimatedGrain);
  }

  @protected
  double sse_decode_f_32(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return deserializer.buffer.getFloat32();
  }

  @protected
  F32Array3 sse_decode_f_32_array_3(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_list_prim_f_32_strict(deserializer);
    return F32Array3(inner);
  }

  @protected
  F32Array4 sse_decode_f_32_array_4(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_list_prim_f_32_strict(deserializer);
    return F32Array4(inner);
  }

  @protected
  F32Array8 sse_decode_f_32_array_8(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_list_prim_f_32_strict(deserializer);
    return F32Array8(inner);
  }

  @protected
  double sse_decode_f_64(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return deserializer.buffer.getFloat64();
  }

  @protected
  FilmExpiry sse_decode_film_expiry(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return FilmExpiry.values[inner];
  }

  @protected
  FilmFormatGauge sse_decode_film_format_gauge(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return FilmFormatGauge.values[inner];
  }

  @protected
  FilmRecipe sse_decode_film_recipe(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_smartAwb = sse_decode_bool(deserializer);
    var var_temperature = sse_decode_f_32(deserializer);
    var var_tint = sse_decode_f_32(deserializer);
    var var_smartExposure = sse_decode_bool(deserializer);
    var var_shadowLift = sse_decode_f_32(deserializer);
    var var_highlightRolloff = sse_decode_f_32(deserializer);
    var var_saturation = sse_decode_f_32(deserializer);
    var var_contrast = sse_decode_f_32(deserializer);
    var var_clarity = sse_decode_f_32(deserializer);
    var var_sharpening = sse_decode_f_32(deserializer);
    var var_denoiseChroma = sse_decode_f_32(deserializer);
    var var_denoiseLuma = sse_decode_f_32(deserializer);
    var var_facePriorityWeight = sse_decode_f_32(deserializer);
    var var_vignetteAmount = sse_decode_f_32(deserializer);
    var var_hdrIntensity = sse_decode_f_32(deserializer);
    var var_curvesMidpoint = sse_decode_f_32(deserializer);
    var var_lightLeakIntensity = sse_decode_f_32(deserializer);
    var var_halationAmount = sse_decode_f_32(deserializer);
    var var_grainAmount = sse_decode_f_32(deserializer);
    var var_grainRoughness = sse_decode_f_32(deserializer);
    var var_grainColorCorrelation = sse_decode_f_32(deserializer);
    var var_chromaticAberrationAmount = sse_decode_f_32(deserializer);
    var var_lensDistortionAmount = sse_decode_f_32(deserializer);
    var var_iso = sse_decode_u_32(deserializer);
    var var_exposureTimeNs = sse_decode_u_64(deserializer);
    var var_exposureCompensation = sse_decode_f_32(deserializer);
    var var_filmStock = sse_decode_opt_box_autoadd_film_stock_id(deserializer);
    var var_colorMatrix = sse_decode_list_prim_f_32_strict(deserializer);
    var var_name = sse_decode_String(deserializer);
    var var_author = sse_decode_String(deserializer);
    var var_description = sse_decode_String(deserializer);
    var var_peakingSensitivity = sse_decode_f_32(deserializer);
    var var_peakingColor = sse_decode_focus_peaking_color(deserializer);
    var var_overlays = sse_decode_monitoring_overlays(deserializer);
    var var_curvesToeR = sse_decode_f_32(deserializer);
    var var_curvesToeG = sse_decode_f_32(deserializer);
    var var_curvesToeB = sse_decode_f_32(deserializer);
    var var_curvesShoulderR = sse_decode_f_32(deserializer);
    var var_curvesShoulderG = sse_decode_f_32(deserializer);
    var var_curvesShoulderB = sse_decode_f_32(deserializer);
    var var_hslSatReds = sse_decode_f_32(deserializer);
    var var_hslSatOranges = sse_decode_f_32(deserializer);
    var var_hslSatYellows = sse_decode_f_32(deserializer);
    var var_hslSatGreens = sse_decode_f_32(deserializer);
    var var_hslSatCyans = sse_decode_f_32(deserializer);
    var var_hslSatBlues = sse_decode_f_32(deserializer);
    var var_hslSatPurples = sse_decode_f_32(deserializer);
    var var_hslSatMagentas = sse_decode_f_32(deserializer);
    var var_hslLumReds = sse_decode_f_32(deserializer);
    var var_hslLumOranges = sse_decode_f_32(deserializer);
    var var_hslLumYellows = sse_decode_f_32(deserializer);
    var var_hslLumGreens = sse_decode_f_32(deserializer);
    var var_hslLumCyans = sse_decode_f_32(deserializer);
    var var_hslLumBlues = sse_decode_f_32(deserializer);
    var var_hslLumPurples = sse_decode_f_32(deserializer);
    var var_hslLumMagentas = sse_decode_f_32(deserializer);
    var var_splitShadowHue = sse_decode_f_32(deserializer);
    var var_splitShadowSaturation = sse_decode_f_32(deserializer);
    var var_splitHighlightHue = sse_decode_f_32(deserializer);
    var var_splitHighlightSaturation = sse_decode_f_32(deserializer);
    var var_splitBalance = sse_decode_f_32(deserializer);
    var var_time = sse_decode_f_32(deserializer);
    var var_logMode = sse_decode_sensor_log_mode(deserializer);
    var var_tonemapMode = sse_decode_tonemap_mode(deserializer);
    var var_blackLevel = sse_decode_f_32(deserializer);
    var var_isRaw = sse_decode_recipe_input_domain(deserializer);
    var var_colorSpace = sse_decode_output_color_space(deserializer);
    var var_dpcThreshold = sse_decode_f_32(deserializer);
    var var_gicThreshold = sse_decode_f_32(deserializer);
    var var_lensShadingR = sse_decode_f_32(deserializer);
    var var_lensShadingG = sse_decode_f_32(deserializer);
    var var_lensShadingB = sse_decode_f_32(deserializer);
    var var_localTonemapStrength = sse_decode_f_32(deserializer);
    var var_monoContrastFilter = sse_decode_mono_contrast_filter(deserializer);
    var var_flareAnamorphicStreak = sse_decode_f_32(deserializer);
    var var_flareStreakTint = sse_decode_anamorphic_coating(deserializer);
    var var_flareGhostIntensity = sse_decode_f_32(deserializer);
    var var_spectralDispersionAmount = sse_decode_f_32(deserializer);
    var var_apertureBlades = sse_decode_aperture_blade_count(deserializer);
    var var_lensDistortionK2 = sse_decode_f_32(deserializer);
    var var_desqueezeRatio = sse_decode_anamorphic_desqueeze(deserializer);
    var var_framingMask = sse_decode_framing_aspect_ratio(deserializer);
    var var_framingMaskMode = sse_decode_framing_mask_opacity(deserializer);
    var var_darkroomToner = sse_decode_darkroom_toner(deserializer);
    var var_tonerIntensity = sse_decode_f_32(deserializer);
    var var_tonerBalance = sse_decode_f_32(deserializer);
    var var_hdGamma = sse_decode_f_32(deserializer);
    var var_hdToe = sse_decode_f_32(deserializer);
    var var_hdShoulder = sse_decode_f_32(deserializer);
    var var_crossProcessMode = sse_decode_cross_process_mode(deserializer);
    var var_solarizationMode = sse_decode_solarization_mode(deserializer);
    var var_solarizationIntensity = sse_decode_f_32(deserializer);
    var var_solarizationThreshold = sse_decode_f_32(deserializer);
    var var_bleachBypassMode = sse_decode_bleach_bypass_mode(deserializer);
    var var_bleachBypassIntensity = sse_decode_f_32(deserializer);
    var var_infraredMode = sse_decode_infrared_mode(deserializer);
    var var_infraredIntensity = sse_decode_f_32(deserializer);
    var var_hslHueRed = sse_decode_f_32(deserializer);
    var var_hslHueOrange = sse_decode_f_32(deserializer);
    var var_hslHueYellow = sse_decode_f_32(deserializer);
    var var_hslHueGreen = sse_decode_f_32(deserializer);
    var var_hslHueAqua = sse_decode_f_32(deserializer);
    var var_hslHueBlue = sse_decode_f_32(deserializer);
    var var_hslHuePurple = sse_decode_f_32(deserializer);
    var var_hslHueMagenta = sse_decode_f_32(deserializer);
    var var_filmFormatGauge = sse_decode_film_format_gauge(deserializer);
    var var_captureSharpening = sse_decode_f_32(deserializer);
    var var_dirCouplerStrength = sse_decode_f_32(deserializer);
    var var_negativeScanInversion = sse_decode_bool(deserializer);
    var var_horizonRollDeg = sse_decode_f_32(deserializer);
    var var_keystonePitch = sse_decode_f_32(deserializer);
    var var_keystoneYaw = sse_decode_f_32(deserializer);
    var var_defaultExposureEv = sse_decode_f_32(deserializer);
    var var_awbShiftKelvin = sse_decode_f_32(deserializer);
    var var_awbShiftTint = sse_decode_f_32(deserializer);
    var var_defringeAmount = sse_decode_f_32(deserializer);
    var var_moireSuppression = sse_decode_f_32(deserializer);
    var var_diffusionAmount = sse_decode_f_32(deserializer);
    var var_dehazeAmount = sse_decode_f_32(deserializer);
    var var_hdrHeadroom = sse_decode_f_32(deserializer);
    var var_lensCorrection = sse_decode_lens_correction_mode(deserializer);
    var var_stockIntensity = sse_decode_f_32(deserializer);
    var var_colorBalanceThreeWay =
        sse_decode_color_balance_three_way(deserializer);
    var var_colorSlices = sse_decode_list_targeted_color_slice(deserializer);
    var var_spotHeals = sse_decode_list_spot_heal_stroke(deserializer);
    var var_localLayers = sse_decode_list_local_adjustment_layer(deserializer);
    var var_opticalMistProfile = sse_decode_optical_mist_profile(deserializer);
    var var_opticalMistStrength = sse_decode_f_32(deserializer);
    var var_opticalMistScale = sse_decode_f_32(deserializer);
    var var_opticalMistWarmth = sse_decode_f_32(deserializer);
    var var_spectralGlassFilter =
        sse_decode_spectral_glass_filter(deserializer);
    var var_spectralCustomFilter =
        sse_decode_opt_box_autoadd_spectral_custom_filter(deserializer);
    var var_negativeScanConfig =
        sse_decode_opt_box_autoadd_negative_scan_config(deserializer);
    var var_dirCouplerMode = sse_decode_dir_coupler_mode(deserializer);
    var var_spectralEmulsionMode =
        sse_decode_spectral_emulsion_mode(deserializer);
    var var_spectralEnlargerConfig =
        sse_decode_opt_box_autoadd_spectral_enlarger_config(deserializer);
    var var_halationBounces = sse_decode_u_32(deserializer);
    var var_halationEnergyConserving =
        sse_decode_halation_response_mode(deserializer);
    var var_halationHighlightBoost = sse_decode_f_32(deserializer);
    var var_colorCurves =
        sse_decode_opt_box_autoadd_color_curves_config(deserializer);
    var var_gamutWarningSpace = sse_decode_gamut_warning_space(deserializer);
    var var_channelIsolationMode =
        sse_decode_channel_isolation_mode(deserializer);
    var var_dehazeMode = sse_decode_dehaze_mode(deserializer);
    var var_graduatedNd =
        sse_decode_opt_box_autoadd_graduated_nd_recipe(deserializer);
    var var_localContrastMode = sse_decode_local_contrast_mode(deserializer);
    var var_localLaplacianConfig =
        sse_decode_opt_box_autoadd_local_laplacian_config(deserializer);
    var var_highlightReconstruct =
        sse_decode_highlight_reconstruct_config(deserializer);
    var var_vignetteMidpoint = sse_decode_f_32(deserializer);
    var var_vignetteFeather = sse_decode_f_32(deserializer);
    return FilmRecipe(
        smartAwb: var_smartAwb,
        temperature: var_temperature,
        tint: var_tint,
        smartExposure: var_smartExposure,
        shadowLift: var_shadowLift,
        highlightRolloff: var_highlightRolloff,
        saturation: var_saturation,
        contrast: var_contrast,
        clarity: var_clarity,
        sharpening: var_sharpening,
        denoiseChroma: var_denoiseChroma,
        denoiseLuma: var_denoiseLuma,
        facePriorityWeight: var_facePriorityWeight,
        vignetteAmount: var_vignetteAmount,
        hdrIntensity: var_hdrIntensity,
        curvesMidpoint: var_curvesMidpoint,
        lightLeakIntensity: var_lightLeakIntensity,
        halationAmount: var_halationAmount,
        grainAmount: var_grainAmount,
        grainRoughness: var_grainRoughness,
        grainColorCorrelation: var_grainColorCorrelation,
        chromaticAberrationAmount: var_chromaticAberrationAmount,
        lensDistortionAmount: var_lensDistortionAmount,
        iso: var_iso,
        exposureTimeNs: var_exposureTimeNs,
        exposureCompensation: var_exposureCompensation,
        filmStock: var_filmStock,
        colorMatrix: var_colorMatrix,
        name: var_name,
        author: var_author,
        description: var_description,
        peakingSensitivity: var_peakingSensitivity,
        peakingColor: var_peakingColor,
        overlays: var_overlays,
        curvesToeR: var_curvesToeR,
        curvesToeG: var_curvesToeG,
        curvesToeB: var_curvesToeB,
        curvesShoulderR: var_curvesShoulderR,
        curvesShoulderG: var_curvesShoulderG,
        curvesShoulderB: var_curvesShoulderB,
        hslSatReds: var_hslSatReds,
        hslSatOranges: var_hslSatOranges,
        hslSatYellows: var_hslSatYellows,
        hslSatGreens: var_hslSatGreens,
        hslSatCyans: var_hslSatCyans,
        hslSatBlues: var_hslSatBlues,
        hslSatPurples: var_hslSatPurples,
        hslSatMagentas: var_hslSatMagentas,
        hslLumReds: var_hslLumReds,
        hslLumOranges: var_hslLumOranges,
        hslLumYellows: var_hslLumYellows,
        hslLumGreens: var_hslLumGreens,
        hslLumCyans: var_hslLumCyans,
        hslLumBlues: var_hslLumBlues,
        hslLumPurples: var_hslLumPurples,
        hslLumMagentas: var_hslLumMagentas,
        splitShadowHue: var_splitShadowHue,
        splitShadowSaturation: var_splitShadowSaturation,
        splitHighlightHue: var_splitHighlightHue,
        splitHighlightSaturation: var_splitHighlightSaturation,
        splitBalance: var_splitBalance,
        time: var_time,
        logMode: var_logMode,
        tonemapMode: var_tonemapMode,
        blackLevel: var_blackLevel,
        isRaw: var_isRaw,
        colorSpace: var_colorSpace,
        dpcThreshold: var_dpcThreshold,
        gicThreshold: var_gicThreshold,
        lensShadingR: var_lensShadingR,
        lensShadingG: var_lensShadingG,
        lensShadingB: var_lensShadingB,
        localTonemapStrength: var_localTonemapStrength,
        monoContrastFilter: var_monoContrastFilter,
        flareAnamorphicStreak: var_flareAnamorphicStreak,
        flareStreakTint: var_flareStreakTint,
        flareGhostIntensity: var_flareGhostIntensity,
        spectralDispersionAmount: var_spectralDispersionAmount,
        apertureBlades: var_apertureBlades,
        lensDistortionK2: var_lensDistortionK2,
        desqueezeRatio: var_desqueezeRatio,
        framingMask: var_framingMask,
        framingMaskMode: var_framingMaskMode,
        darkroomToner: var_darkroomToner,
        tonerIntensity: var_tonerIntensity,
        tonerBalance: var_tonerBalance,
        hdGamma: var_hdGamma,
        hdToe: var_hdToe,
        hdShoulder: var_hdShoulder,
        crossProcessMode: var_crossProcessMode,
        solarizationMode: var_solarizationMode,
        solarizationIntensity: var_solarizationIntensity,
        solarizationThreshold: var_solarizationThreshold,
        bleachBypassMode: var_bleachBypassMode,
        bleachBypassIntensity: var_bleachBypassIntensity,
        infraredMode: var_infraredMode,
        infraredIntensity: var_infraredIntensity,
        hslHueRed: var_hslHueRed,
        hslHueOrange: var_hslHueOrange,
        hslHueYellow: var_hslHueYellow,
        hslHueGreen: var_hslHueGreen,
        hslHueAqua: var_hslHueAqua,
        hslHueBlue: var_hslHueBlue,
        hslHuePurple: var_hslHuePurple,
        hslHueMagenta: var_hslHueMagenta,
        filmFormatGauge: var_filmFormatGauge,
        captureSharpening: var_captureSharpening,
        dirCouplerStrength: var_dirCouplerStrength,
        negativeScanInversion: var_negativeScanInversion,
        horizonRollDeg: var_horizonRollDeg,
        keystonePitch: var_keystonePitch,
        keystoneYaw: var_keystoneYaw,
        defaultExposureEv: var_defaultExposureEv,
        awbShiftKelvin: var_awbShiftKelvin,
        awbShiftTint: var_awbShiftTint,
        defringeAmount: var_defringeAmount,
        moireSuppression: var_moireSuppression,
        diffusionAmount: var_diffusionAmount,
        dehazeAmount: var_dehazeAmount,
        hdrHeadroom: var_hdrHeadroom,
        lensCorrection: var_lensCorrection,
        stockIntensity: var_stockIntensity,
        colorBalanceThreeWay: var_colorBalanceThreeWay,
        colorSlices: var_colorSlices,
        spotHeals: var_spotHeals,
        localLayers: var_localLayers,
        opticalMistProfile: var_opticalMistProfile,
        opticalMistStrength: var_opticalMistStrength,
        opticalMistScale: var_opticalMistScale,
        opticalMistWarmth: var_opticalMistWarmth,
        spectralGlassFilter: var_spectralGlassFilter,
        spectralCustomFilter: var_spectralCustomFilter,
        negativeScanConfig: var_negativeScanConfig,
        dirCouplerMode: var_dirCouplerMode,
        spectralEmulsionMode: var_spectralEmulsionMode,
        spectralEnlargerConfig: var_spectralEnlargerConfig,
        halationBounces: var_halationBounces,
        halationEnergyConserving: var_halationEnergyConserving,
        halationHighlightBoost: var_halationHighlightBoost,
        colorCurves: var_colorCurves,
        gamutWarningSpace: var_gamutWarningSpace,
        channelIsolationMode: var_channelIsolationMode,
        dehazeMode: var_dehazeMode,
        graduatedNd: var_graduatedNd,
        localContrastMode: var_localContrastMode,
        localLaplacianConfig: var_localLaplacianConfig,
        highlightReconstruct: var_highlightReconstruct,
        vignetteMidpoint: var_vignetteMidpoint,
        vignetteFeather: var_vignetteFeather);
  }

  @protected
  FilmSimLook sse_decode_film_sim_look(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_name = sse_decode_String(deserializer);
    var var_author = sse_decode_String(deserializer);
    var var_description = sse_decode_String(deserializer);
    var var_filmStock = sse_decode_opt_box_autoadd_film_stock_id(deserializer);
    var var_stockIntensity = sse_decode_f_32(deserializer);
    var var_colorMatrix = sse_decode_list_prim_f_32_strict(deserializer);
    var var_tonemapMode = sse_decode_tonemap_mode(deserializer);
    var var_hdrHeadroom = sse_decode_f_32(deserializer);
    var var_dirCouplerStrength = sse_decode_f_32(deserializer);
    var var_dirCouplerMode = sse_decode_dir_coupler_mode(deserializer);
    var var_spectralEmulsionMode =
        sse_decode_spectral_emulsion_mode(deserializer);
    var var_spectralEnlargerConfig =
        sse_decode_opt_box_autoadd_spectral_enlarger_config(deserializer);
    var var_spectralCustomFilter =
        sse_decode_opt_box_autoadd_spectral_custom_filter(deserializer);
    var var_defaultExposureEv = sse_decode_f_32(deserializer);
    var var_awbShiftKelvin = sse_decode_f_32(deserializer);
    var var_awbShiftTint = sse_decode_f_32(deserializer);
    var var_contrast = sse_decode_f_32(deserializer);
    var var_curvesMidpoint = sse_decode_f_32(deserializer);
    var var_hdGamma = sse_decode_f_32(deserializer);
    var var_hdToe = sse_decode_f_32(deserializer);
    var var_hdShoulder = sse_decode_f_32(deserializer);
    var var_curvesToeR = sse_decode_f_32(deserializer);
    var var_curvesToeG = sse_decode_f_32(deserializer);
    var var_curvesToeB = sse_decode_f_32(deserializer);
    var var_curvesShoulderR = sse_decode_f_32(deserializer);
    var var_curvesShoulderG = sse_decode_f_32(deserializer);
    var var_curvesShoulderB = sse_decode_f_32(deserializer);
    var var_saturation = sse_decode_f_32(deserializer);
    var var_hslSatReds = sse_decode_f_32(deserializer);
    var var_hslSatOranges = sse_decode_f_32(deserializer);
    var var_hslSatYellows = sse_decode_f_32(deserializer);
    var var_hslSatGreens = sse_decode_f_32(deserializer);
    var var_hslSatCyans = sse_decode_f_32(deserializer);
    var var_hslSatBlues = sse_decode_f_32(deserializer);
    var var_hslSatPurples = sse_decode_f_32(deserializer);
    var var_hslSatMagentas = sse_decode_f_32(deserializer);
    var var_hslLumReds = sse_decode_f_32(deserializer);
    var var_hslLumOranges = sse_decode_f_32(deserializer);
    var var_hslLumYellows = sse_decode_f_32(deserializer);
    var var_hslLumGreens = sse_decode_f_32(deserializer);
    var var_hslLumCyans = sse_decode_f_32(deserializer);
    var var_hslLumBlues = sse_decode_f_32(deserializer);
    var var_hslLumPurples = sse_decode_f_32(deserializer);
    var var_hslLumMagentas = sse_decode_f_32(deserializer);
    var var_hslHueRed = sse_decode_f_32(deserializer);
    var var_hslHueOrange = sse_decode_f_32(deserializer);
    var var_hslHueYellow = sse_decode_f_32(deserializer);
    var var_hslHueGreen = sse_decode_f_32(deserializer);
    var var_hslHueAqua = sse_decode_f_32(deserializer);
    var var_hslHueBlue = sse_decode_f_32(deserializer);
    var var_hslHuePurple = sse_decode_f_32(deserializer);
    var var_hslHueMagenta = sse_decode_f_32(deserializer);
    var var_splitShadowHue = sse_decode_f_32(deserializer);
    var var_splitShadowSaturation = sse_decode_f_32(deserializer);
    var var_splitHighlightHue = sse_decode_f_32(deserializer);
    var var_splitHighlightSaturation = sse_decode_f_32(deserializer);
    var var_splitBalance = sse_decode_f_32(deserializer);
    var var_colorBalanceThreeWay =
        sse_decode_color_balance_three_way(deserializer);
    var var_baseFilmFormatGauge = sse_decode_film_format_gauge(deserializer);
    var var_baseGrainAmount = sse_decode_f_32(deserializer);
    var var_baseGrainRoughness = sse_decode_f_32(deserializer);
    var var_baseGrainColorCorrelation = sse_decode_f_32(deserializer);
    var var_baseHalationAmount = sse_decode_f_32(deserializer);
    var var_baseHalationBounces = sse_decode_u_32(deserializer);
    var var_baseHalationEnergyConserving =
        sse_decode_halation_response_mode(deserializer);
    var var_baseHalationHighlightBoost = sse_decode_f_32(deserializer);
    var var_baseOpticalMistProfile =
        sse_decode_optical_mist_profile(deserializer);
    var var_baseOpticalMistStrength = sse_decode_f_32(deserializer);
    var var_baseOpticalMistScale = sse_decode_f_32(deserializer);
    var var_baseOpticalMistWarmth = sse_decode_f_32(deserializer);
    var var_baseDiffusionAmount = sse_decode_f_32(deserializer);
    var var_baseSpectralGlassFilter =
        sse_decode_spectral_glass_filter(deserializer);
    var var_baseMonoContrastFilter =
        sse_decode_mono_contrast_filter(deserializer);
    var var_baseInfraredMode = sse_decode_infrared_mode(deserializer);
    var var_baseInfraredIntensity = sse_decode_f_32(deserializer);
    var var_baseLightLeakIntensity = sse_decode_f_32(deserializer);
    var var_baseVignetteAmount = sse_decode_f_32(deserializer);
    var var_baseVignetteMidpoint = sse_decode_f_32(deserializer);
    var var_baseVignetteFeather = sse_decode_f_32(deserializer);
    var var_baseFlareAnamorphicStreak = sse_decode_f_32(deserializer);
    var var_baseFlareStreakTint = sse_decode_anamorphic_coating(deserializer);
    var var_baseFlareGhostIntensity = sse_decode_f_32(deserializer);
    var var_baseSpectralDispersionAmount = sse_decode_f_32(deserializer);
    var var_baseApertureBlades = sse_decode_aperture_blade_count(deserializer);
    var var_baseClarity = sse_decode_f_32(deserializer);
    var var_baseDehazeAmount = sse_decode_f_32(deserializer);
    var var_baseCrossProcessMode = sse_decode_cross_process_mode(deserializer);
    var var_baseBleachBypassMode = sse_decode_bleach_bypass_mode(deserializer);
    var var_baseBleachBypassIntensity = sse_decode_f_32(deserializer);
    var var_baseDarkroomToner = sse_decode_darkroom_toner(deserializer);
    var var_baseTonerIntensity = sse_decode_f_32(deserializer);
    var var_baseTonerBalance = sse_decode_f_32(deserializer);
    var var_baseSolarizationMode = sse_decode_solarization_mode(deserializer);
    var var_baseSolarizationIntensity = sse_decode_f_32(deserializer);
    var var_baseSolarizationThreshold = sse_decode_f_32(deserializer);
    return FilmSimLook(
        name: var_name,
        author: var_author,
        description: var_description,
        filmStock: var_filmStock,
        stockIntensity: var_stockIntensity,
        colorMatrix: var_colorMatrix,
        tonemapMode: var_tonemapMode,
        hdrHeadroom: var_hdrHeadroom,
        dirCouplerStrength: var_dirCouplerStrength,
        dirCouplerMode: var_dirCouplerMode,
        spectralEmulsionMode: var_spectralEmulsionMode,
        spectralEnlargerConfig: var_spectralEnlargerConfig,
        spectralCustomFilter: var_spectralCustomFilter,
        defaultExposureEv: var_defaultExposureEv,
        awbShiftKelvin: var_awbShiftKelvin,
        awbShiftTint: var_awbShiftTint,
        contrast: var_contrast,
        curvesMidpoint: var_curvesMidpoint,
        hdGamma: var_hdGamma,
        hdToe: var_hdToe,
        hdShoulder: var_hdShoulder,
        curvesToeR: var_curvesToeR,
        curvesToeG: var_curvesToeG,
        curvesToeB: var_curvesToeB,
        curvesShoulderR: var_curvesShoulderR,
        curvesShoulderG: var_curvesShoulderG,
        curvesShoulderB: var_curvesShoulderB,
        saturation: var_saturation,
        hslSatReds: var_hslSatReds,
        hslSatOranges: var_hslSatOranges,
        hslSatYellows: var_hslSatYellows,
        hslSatGreens: var_hslSatGreens,
        hslSatCyans: var_hslSatCyans,
        hslSatBlues: var_hslSatBlues,
        hslSatPurples: var_hslSatPurples,
        hslSatMagentas: var_hslSatMagentas,
        hslLumReds: var_hslLumReds,
        hslLumOranges: var_hslLumOranges,
        hslLumYellows: var_hslLumYellows,
        hslLumGreens: var_hslLumGreens,
        hslLumCyans: var_hslLumCyans,
        hslLumBlues: var_hslLumBlues,
        hslLumPurples: var_hslLumPurples,
        hslLumMagentas: var_hslLumMagentas,
        hslHueRed: var_hslHueRed,
        hslHueOrange: var_hslHueOrange,
        hslHueYellow: var_hslHueYellow,
        hslHueGreen: var_hslHueGreen,
        hslHueAqua: var_hslHueAqua,
        hslHueBlue: var_hslHueBlue,
        hslHuePurple: var_hslHuePurple,
        hslHueMagenta: var_hslHueMagenta,
        splitShadowHue: var_splitShadowHue,
        splitShadowSaturation: var_splitShadowSaturation,
        splitHighlightHue: var_splitHighlightHue,
        splitHighlightSaturation: var_splitHighlightSaturation,
        splitBalance: var_splitBalance,
        colorBalanceThreeWay: var_colorBalanceThreeWay,
        baseFilmFormatGauge: var_baseFilmFormatGauge,
        baseGrainAmount: var_baseGrainAmount,
        baseGrainRoughness: var_baseGrainRoughness,
        baseGrainColorCorrelation: var_baseGrainColorCorrelation,
        baseHalationAmount: var_baseHalationAmount,
        baseHalationBounces: var_baseHalationBounces,
        baseHalationEnergyConserving: var_baseHalationEnergyConserving,
        baseHalationHighlightBoost: var_baseHalationHighlightBoost,
        baseOpticalMistProfile: var_baseOpticalMistProfile,
        baseOpticalMistStrength: var_baseOpticalMistStrength,
        baseOpticalMistScale: var_baseOpticalMistScale,
        baseOpticalMistWarmth: var_baseOpticalMistWarmth,
        baseDiffusionAmount: var_baseDiffusionAmount,
        baseSpectralGlassFilter: var_baseSpectralGlassFilter,
        baseMonoContrastFilter: var_baseMonoContrastFilter,
        baseInfraredMode: var_baseInfraredMode,
        baseInfraredIntensity: var_baseInfraredIntensity,
        baseLightLeakIntensity: var_baseLightLeakIntensity,
        baseVignetteAmount: var_baseVignetteAmount,
        baseVignetteMidpoint: var_baseVignetteMidpoint,
        baseVignetteFeather: var_baseVignetteFeather,
        baseFlareAnamorphicStreak: var_baseFlareAnamorphicStreak,
        baseFlareStreakTint: var_baseFlareStreakTint,
        baseFlareGhostIntensity: var_baseFlareGhostIntensity,
        baseSpectralDispersionAmount: var_baseSpectralDispersionAmount,
        baseApertureBlades: var_baseApertureBlades,
        baseClarity: var_baseClarity,
        baseDehazeAmount: var_baseDehazeAmount,
        baseCrossProcessMode: var_baseCrossProcessMode,
        baseBleachBypassMode: var_baseBleachBypassMode,
        baseBleachBypassIntensity: var_baseBleachBypassIntensity,
        baseDarkroomToner: var_baseDarkroomToner,
        baseTonerIntensity: var_baseTonerIntensity,
        baseTonerBalance: var_baseTonerBalance,
        baseSolarizationMode: var_baseSolarizationMode,
        baseSolarizationIntensity: var_baseSolarizationIntensity,
        baseSolarizationThreshold: var_baseSolarizationThreshold);
  }

  @protected
  FilmStockCategory sse_decode_film_stock_category(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return FilmStockCategory.values[inner];
  }

  @protected
  FilmStockId sse_decode_film_stock_id(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return FilmStockId.values[inner];
  }

  @protected
  FilmStockPreset sse_decode_film_stock_preset(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_id = sse_decode_film_stock_id(deserializer);
    var var_slug = sse_decode_String(deserializer);
    var var_name = sse_decode_String(deserializer);
    var var_code = sse_decode_String(deserializer);
    var var_tagline = sse_decode_String(deserializer);
    var var_category = sse_decode_film_stock_category(deserializer);
    var var_isoNative = sse_decode_u_32(deserializer);
    var var_characteristicSummary = sse_decode_String(deserializer);
    var var_accentHex = sse_decode_u_32(deserializer);
    var var_lutAssetName = sse_decode_opt_String(deserializer);
    var var_recipe = sse_decode_film_recipe(deserializer);
    return FilmStockPreset(
        id: var_id,
        slug: var_slug,
        name: var_name,
        code: var_code,
        tagline: var_tagline,
        category: var_category,
        isoNative: var_isoNative,
        characteristicSummary: var_characteristicSummary,
        accentHex: var_accentHex,
        lutAssetName: var_lutAssetName,
        recipe: var_recipe);
  }

  @protected
  FilmicDocumentFormat sse_decode_filmic_document_format(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return FilmicDocumentFormat.values[inner];
  }

  @protected
  FinishingPlan sse_decode_finishing_plan(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_storedSize = sse_decode_pixel_size(deserializer);
    var var_displayCrop = sse_decode_pixel_rect(deserializer);
    var var_sensorCrop = sse_decode_pixel_rect(deserializer);
    var var_orientation = sse_decode_tiff_orientation(deserializer);
    var var_outputSize = sse_decode_pixel_size(deserializer);
    var var_previewSize = sse_decode_pixel_size(deserializer);
    return FinishingPlan(
        storedSize: var_storedSize,
        displayCrop: var_displayCrop,
        sensorCrop: var_sensorCrop,
        orientation: var_orientation,
        outputSize: var_outputSize,
        previewSize: var_previewSize);
  }

  @protected
  FocusPeakingColor sse_decode_focus_peaking_color(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return FocusPeakingColor.values[inner];
  }

  @protected
  FrameScopes sse_decode_frame_scopes(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_lumaHistogram = sse_decode_list_prim_u_32_strict(deserializer);
    var var_redHistogram = sse_decode_list_prim_u_32_strict(deserializer);
    var var_greenHistogram = sse_decode_list_prim_u_32_strict(deserializer);
    var var_blueHistogram = sse_decode_list_prim_u_32_strict(deserializer);
    var var_waveformColumns = sse_decode_list_waveform_column(deserializer);
    var var_shadowClippingRatio = sse_decode_f_32(deserializer);
    var var_highlightClippingRatio = sse_decode_f_32(deserializer);
    var var_meanLumaIre = sse_decode_f_32(deserializer);
    var var_dynamicRangeStops = sse_decode_f_32(deserializer);
    var var_focusSharpnessScore = sse_decode_f_32(deserializer);
    var var_estimatedTemperatureK = sse_decode_f_32(deserializer);
    var var_estimatedTint = sse_decode_f_32(deserializer);
    var var_vectorscopeBins = sse_decode_list_prim_f_32_strict(deserializer);
    var var_rgbParadeBins = sse_decode_list_prim_f_32_strict(deserializer);
    return FrameScopes(
        lumaHistogram: var_lumaHistogram,
        redHistogram: var_redHistogram,
        greenHistogram: var_greenHistogram,
        blueHistogram: var_blueHistogram,
        waveformColumns: var_waveformColumns,
        shadowClippingRatio: var_shadowClippingRatio,
        highlightClippingRatio: var_highlightClippingRatio,
        meanLumaIre: var_meanLumaIre,
        dynamicRangeStops: var_dynamicRangeStops,
        focusSharpnessScore: var_focusSharpnessScore,
        estimatedTemperatureK: var_estimatedTemperatureK,
        estimatedTint: var_estimatedTint,
        vectorscopeBins: var_vectorscopeBins,
        rgbParadeBins: var_rgbParadeBins);
  }

  @protected
  FramingAspectRatio sse_decode_framing_aspect_ratio(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return FramingAspectRatio.values[inner];
  }

  @protected
  FramingMaskOpacity sse_decode_framing_mask_opacity(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return FramingMaskOpacity.values[inner];
  }

  @protected
  FramingSpec sse_decode_framing_spec(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_cropFactor = sse_decode_f_32(deserializer);
    var var_aspect = sse_decode_aspect_frame(deserializer);
    return FramingSpec(cropFactor: var_cropFactor, aspect: var_aspect);
  }

  @protected
  FrbInteractiveLodKind sse_decode_frb_interactive_lod_kind(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return FrbInteractiveLodKind.values[inner];
  }

  @protected
  FrbInteractiveLodMode sse_decode_frb_interactive_lod_mode(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_kind = sse_decode_frb_interactive_lod_kind(deserializer);
    var var_scrubbingDivisor = sse_decode_u_32(deserializer);
    return FrbInteractiveLodMode(
        kind: var_kind, scrubbingDivisor: var_scrubbingDivisor);
  }

  @protected
  FrbLutExportArtifact sse_decode_frb_lut_export_artifact(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_relativePath = sse_decode_String(deserializer);
    var var_bytes = sse_decode_list_prim_u_8_strict(deserializer);
    return FrbLutExportArtifact(
        relativePath: var_relativePath, bytes: var_bytes);
  }

  @protected
  FrbLutExportFormat sse_decode_frb_lut_export_format(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return FrbLutExportFormat.values[inner];
  }

  @protected
  FrbLutExportQaSummary sse_decode_frb_lut_export_qa_summary(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_dimension = sse_decode_u_32(deserializer);
    var var_negativeJacobianCells = sse_decode_u_32(deserializer);
    var var_neutralReversals = sse_decode_u_32(deserializer);
    var var_maxSecondDiff = sse_decode_f_32(deserializer);
    var var_meanDeltaE00 = sse_decode_f_32(deserializer);
    var var_p99DeltaE00 = sse_decode_f_32(deserializer);
    var var_maxDeltaE00 = sse_decode_f_32(deserializer);
    var var_lowSplitDimensionWarning = sse_decode_bool(deserializer);
    return FrbLutExportQaSummary(
        dimension: var_dimension,
        negativeJacobianCells: var_negativeJacobianCells,
        neutralReversals: var_neutralReversals,
        maxSecondDiff: var_maxSecondDiff,
        meanDeltaE00: var_meanDeltaE00,
        p99DeltaE00: var_p99DeltaE00,
        maxDeltaE00: var_maxDeltaE00,
        lowSplitDimensionWarning: var_lowSplitDimensionWarning);
  }

  @protected
  FrbLutExportRequest sse_decode_frb_lut_export_request(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_recipe = sse_decode_film_recipe(deserializer);
    var var_stockId = sse_decode_opt_box_autoadd_film_stock_id(deserializer);
    var var_title = sse_decode_String(deserializer);
    var var_fileStem = sse_decode_String(deserializer);
    var var_format = sse_decode_frb_lut_export_format(deserializer);
    var var_inputSpace = sse_decode_lut_input_space(deserializer);
    var var_outputSpace = sse_decode_output_color_space(deserializer);
    var var_dimension = sse_decode_u_32(deserializer);
    var var_haldLevel = sse_decode_u_8(deserializer);
    var var_headerProfile = sse_decode_lut_header_profile(deserializer);
    var var_sdrHeadroomStops = sse_decode_opt_box_autoadd_f_32(deserializer);
    var var_runQa = sse_decode_bool(deserializer);
    return FrbLutExportRequest(
        recipe: var_recipe,
        stockId: var_stockId,
        title: var_title,
        fileStem: var_fileStem,
        format: var_format,
        inputSpace: var_inputSpace,
        outputSpace: var_outputSpace,
        dimension: var_dimension,
        haldLevel: var_haldLevel,
        headerProfile: var_headerProfile,
        sdrHeadroomStops: var_sdrHeadroomStops,
        runQa: var_runQa);
  }

  @protected
  FrbLutExportResult sse_decode_frb_lut_export_result(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_artifacts = sse_decode_list_frb_lut_export_artifact(deserializer);
    var var_qa =
        sse_decode_opt_box_autoadd_frb_lut_export_qa_summary(deserializer);
    var var_summary = sse_decode_String(deserializer);
    return FrbLutExportResult(
        artifacts: var_artifacts, qa: var_qa, summary: var_summary);
  }

  @protected
  FrbPhotoEditDocument sse_decode_frb_photo_edit_document(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_format = sse_decode_filmic_document_format(deserializer);
    var var_fileExtension = sse_decode_String(deserializer);
    var var_nextModifierId = sse_decode_u_64(deserializer);
    var var_negative = sse_decode_negative_develop_state(deserializer);
    var var_stock = sse_decode_film_sim_look(deserializer);
    var var_modifiers = sse_decode_list_frb_recipe_modifier(deserializer);
    var var_colorCurves =
        sse_decode_opt_box_autoadd_color_curves_config(deserializer);
    var var_gamutWarningSpace = sse_decode_gamut_warning_space(deserializer);
    var var_channelIsolationMode =
        sse_decode_channel_isolation_mode(deserializer);
    var var_dehazeMode = sse_decode_dehaze_mode(deserializer);
    var var_graduatedNd =
        sse_decode_opt_box_autoadd_graduated_nd_recipe(deserializer);
    var var_localContrastMode = sse_decode_local_contrast_mode(deserializer);
    var var_localLaplacianConfig =
        sse_decode_opt_box_autoadd_local_laplacian_config(deserializer);
    return FrbPhotoEditDocument(
        format: var_format,
        fileExtension: var_fileExtension,
        nextModifierId: var_nextModifierId,
        negative: var_negative,
        stock: var_stock,
        modifiers: var_modifiers,
        colorCurves: var_colorCurves,
        gamutWarningSpace: var_gamutWarningSpace,
        channelIsolationMode: var_channelIsolationMode,
        dehazeMode: var_dehazeMode,
        graduatedNd: var_graduatedNd,
        localContrastMode: var_localContrastMode,
        localLaplacianConfig: var_localLaplacianConfig);
  }

  @protected
  FrbPrintFrameVisibility sse_decode_frb_print_frame_visibility(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_showFilmSimulation = sse_decode_bool(deserializer);
    var var_showExposureMetadata = sse_decode_bool(deserializer);
    var var_showCaptionLabel = sse_decode_bool(deserializer);
    return FrbPrintFrameVisibility(
        showFilmSimulation: var_showFilmSimulation,
        showExposureMetadata: var_showExposureMetadata,
        showCaptionLabel: var_showCaptionLabel);
  }
}
