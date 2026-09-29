// GENERATED PART FILE - DO NOT EDIT
// ignore_for_file: unused_import, unused_element, unnecessary_import, duplicate_ignore, invalid_use_of_internal_member, annotate_overrides, non_constant_identifier_names, curly_braces_in_flow_control_structures, prefer_const_literals_to_create_immutables, unused_field

part of 'frb_generated.dart';

abstract class RustLibApiImplSse extends RustLibApiImplDco {
  RustLibApiImplSse({
    required super.handler,
    required super.wire,
    required super.generalizedFrbRustBinding,
    required super.portManager,
  });

  @protected
  String sse_decode_String(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_list_prim_u_8_strict(deserializer);
    return utf8.decoder.convert(inner);
  }

  @protected
  AwbAlgorithm sse_decode_awb_algorithm(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return AwbAlgorithm.values[inner];
  }

  @protected
  AwbTelemetry sse_decode_awb_telemetry(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_rGain = sse_decode_f_32(deserializer);
    var var_gGain = sse_decode_f_32(deserializer);
    var var_bGain = sse_decode_f_32(deserializer);
    var var_estimatedTemperatureK = sse_decode_f_32(deserializer);
    var var_estimatedTint = sse_decode_f_32(deserializer);
    return AwbTelemetry(
        rGain: var_rGain,
        gGain: var_gGain,
        bGain: var_bGain,
        estimatedTemperatureK: var_estimatedTemperatureK,
        estimatedTint: var_estimatedTint);
  }

  @protected
  bool sse_decode_bool(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return deserializer.buffer.getUint8() != 0;
  }

  @protected
  FilmRecipe sse_decode_box_autoadd_film_recipe(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_film_recipe(deserializer));
  }

  @protected
  FilmStockId sse_decode_box_autoadd_film_stock_id(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_film_stock_id(deserializer));
  }

  @protected
  CustomLutSummary sse_decode_custom_lut_summary(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_title = sse_decode_String(deserializer);
    var var_dimension = sse_decode_u_32(deserializer);
    var var_latticePoints = sse_decode_u_32(deserializer);
    var var_domainMin = sse_decode_list_prim_f_32_strict(deserializer);
    var var_domainMax = sse_decode_list_prim_f_32_strict(deserializer);
    return CustomLutSummary(
        title: var_title,
        dimension: var_dimension,
        latticePoints: var_latticePoints,
        domainMin: var_domainMin,
        domainMax: var_domainMax);
  }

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
  double sse_decode_f_32(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return deserializer.buffer.getFloat32();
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
    var var_filmStock = sse_decode_String(deserializer);
    var var_colorMatrix = sse_decode_list_prim_f_32_strict(deserializer);
    var var_name = sse_decode_String(deserializer);
    var var_author = sse_decode_String(deserializer);
    var var_description = sse_decode_String(deserializer);
    var var_peakingSensitivity = sse_decode_f_32(deserializer);
    var var_peakingColor = sse_decode_i_32(deserializer);
    var var_zebraStripesEnabled = sse_decode_bool(deserializer);
    var var_falseColorEnabled = sse_decode_bool(deserializer);
    var var_waveformEnabled = sse_decode_bool(deserializer);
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
    var var_logMode = sse_decode_i_32(deserializer);
    var var_tonemapMode = sse_decode_i_32(deserializer);
    var var_blackLevel = sse_decode_f_32(deserializer);
    var var_isRaw = sse_decode_i_32(deserializer);
    var var_colorSpace = sse_decode_String(deserializer);
    var var_dpcThreshold = sse_decode_f_32(deserializer);
    var var_gicThreshold = sse_decode_f_32(deserializer);
    var var_lensShadingR = sse_decode_f_32(deserializer);
    var var_lensShadingG = sse_decode_f_32(deserializer);
    var var_lensShadingB = sse_decode_f_32(deserializer);
    var var_localTonemapStrength = sse_decode_f_32(deserializer);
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
        zebraStripesEnabled: var_zebraStripesEnabled,
        falseColorEnabled: var_falseColorEnabled,
        waveformEnabled: var_waveformEnabled,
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
        localTonemapStrength: var_localTonemapStrength);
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
        estimatedTint: var_estimatedTint);
  }

  @protected
  int sse_decode_i_32(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return deserializer.buffer.getInt32();
  }

  @protected
  List<FilmStockPreset> sse_decode_list_film_stock_preset(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    var len_ = sse_decode_i_32(deserializer);
    var ans_ = <FilmStockPreset>[];
    for (var idx_ = 0; idx_ < len_; ++idx_) {
      ans_.add(sse_decode_film_stock_preset(deserializer));
    }
    return ans_;
  }

  @protected
  List<Uint8List> sse_decode_list_list_prim_u_8_strict(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    var len_ = sse_decode_i_32(deserializer);
    var ans_ = <Uint8List>[];
    for (var idx_ = 0; idx_ < len_; ++idx_) {
      ans_.add(sse_decode_list_prim_u_8_strict(deserializer));
    }
    return ans_;
  }

  @protected
  Float32List sse_decode_list_prim_f_32_strict(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var len_ = sse_decode_i_32(deserializer);
    return deserializer.buffer.getFloat32List(len_);
  }

  @protected
  Uint16List sse_decode_list_prim_u_16_strict(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var len_ = sse_decode_i_32(deserializer);
    return deserializer.buffer.getUint16List(len_);
  }

  @protected
  Uint32List sse_decode_list_prim_u_32_strict(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var len_ = sse_decode_i_32(deserializer);
    return deserializer.buffer.getUint32List(len_);
  }

  @protected
  List<int> sse_decode_list_prim_u_8_loose(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var len_ = sse_decode_i_32(deserializer);
    return deserializer.buffer.getUint8List(len_);
  }

  @protected
  Uint8List sse_decode_list_prim_u_8_strict(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var len_ = sse_decode_i_32(deserializer);
    return deserializer.buffer.getUint8List(len_);
  }

  @protected
  List<WaveformColumn> sse_decode_list_waveform_column(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    var len_ = sse_decode_i_32(deserializer);
    var ans_ = <WaveformColumn>[];
    for (var idx_ = 0; idx_ < len_; ++idx_) {
      ans_.add(sse_decode_waveform_column(deserializer));
    }
    return ans_;
  }

  @protected
  LiveViewfinderFrame sse_decode_live_viewfinder_frame(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_width = sse_decode_u_32(deserializer);
    var var_height = sse_decode_u_32(deserializer);
    var var_gradedBmpBytes = sse_decode_list_prim_u_8_strict(deserializer);
    var var_ungradedBmpBytes = sse_decode_list_prim_u_8_strict(deserializer);
    var var_scopes = sse_decode_frame_scopes(deserializer);
    var var_executionBackend = sse_decode_String(deserializer);
    var var_processingTimeMs = sse_decode_f_32(deserializer);
    return LiveViewfinderFrame(
        width: var_width,
        height: var_height,
        gradedBmpBytes: var_gradedBmpBytes,
        ungradedBmpBytes: var_ungradedBmpBytes,
        scopes: var_scopes,
        executionBackend: var_executionBackend,
        processingTimeMs: var_processingTimeMs);
  }

  @protected
  String? sse_decode_opt_String(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_String(deserializer));
    } else {
      return null;
    }
  }

  @protected
  FilmStockId? sse_decode_opt_box_autoadd_film_stock_id(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_film_stock_id(deserializer));
    } else {
      return null;
    }
  }

  @protected
  Uint8List? sse_decode_opt_list_prim_u_8_strict(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_list_prim_u_8_strict(deserializer));
    } else {
      return null;
    }
  }

  @protected
  RawMetadataInfo sse_decode_raw_metadata_info(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_make = sse_decode_String(deserializer);
    var var_model = sse_decode_String(deserializer);
    var var_width = sse_decode_u_32(deserializer);
    var var_height = sse_decode_u_32(deserializer);
    var var_cfaPattern = sse_decode_String(deserializer);
    var var_wbCoeffs = sse_decode_list_prim_f_32_strict(deserializer);
    var var_blackLevels = sse_decode_list_prim_u_16_strict(deserializer);
    var var_whiteLevels = sse_decode_list_prim_u_16_strict(deserializer);
    return RawMetadataInfo(
        make: var_make,
        model: var_model,
        width: var_width,
        height: var_height,
        cfaPattern: var_cfaPattern,
        wbCoeffs: var_wbCoeffs,
        blackLevels: var_blackLevels,
        whiteLevels: var_whiteLevels);
  }

  @protected
  SyntheticScenePreset sse_decode_synthetic_scene_preset(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return SyntheticScenePreset.values[inner];
  }

  @protected
  ToneCurveSamples sse_decode_tone_curve_samples(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_xAxis = sse_decode_list_prim_f_32_strict(deserializer);
    var var_masterLuma = sse_decode_list_prim_f_32_strict(deserializer);
    var var_red = sse_decode_list_prim_f_32_strict(deserializer);
    var var_green = sse_decode_list_prim_f_32_strict(deserializer);
    var var_blue = sse_decode_list_prim_f_32_strict(deserializer);
    return ToneCurveSamples(
        xAxis: var_xAxis,
        masterLuma: var_masterLuma,
        red: var_red,
        green: var_green,
        blue: var_blue);
  }

  @protected
  int sse_decode_u_16(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return deserializer.buffer.getUint16();
  }

  @protected
  int sse_decode_u_32(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return deserializer.buffer.getUint32();
  }

  @protected
  BigInt sse_decode_u_64(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return deserializer.buffer.getBigUint64();
  }

  @protected
  int sse_decode_u_8(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return deserializer.buffer.getUint8();
  }

  @protected
  void sse_decode_unit(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
  }

  @protected
  WaveformColumn sse_decode_waveform_column(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_xNorm = sse_decode_f_32(deserializer);
    var var_minIre = sse_decode_f_32(deserializer);
    var var_p10Ire = sse_decode_f_32(deserializer);
    var var_medianIre = sse_decode_f_32(deserializer);
    var var_p90Ire = sse_decode_f_32(deserializer);
    var var_maxIre = sse_decode_f_32(deserializer);
    var var_meanRIre = sse_decode_f_32(deserializer);
    var var_meanGIre = sse_decode_f_32(deserializer);
    var var_meanBIre = sse_decode_f_32(deserializer);
    return WaveformColumn(
        xNorm: var_xNorm,
        minIre: var_minIre,
        p10Ire: var_p10Ire,
        medianIre: var_medianIre,
        p90Ire: var_p90Ire,
        maxIre: var_maxIre,
        meanRIre: var_meanRIre,
        meanGIre: var_meanGIre,
        meanBIre: var_meanBIre);
  }

  @protected
  void sse_encode_String(String self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_list_prim_u_8_strict(utf8.encoder.convert(self), serializer);
  }

  @protected
  void sse_encode_awb_algorithm(AwbAlgorithm self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_awb_telemetry(AwbTelemetry self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.rGain, serializer);
    sse_encode_f_32(self.gGain, serializer);
    sse_encode_f_32(self.bGain, serializer);
    sse_encode_f_32(self.estimatedTemperatureK, serializer);
    sse_encode_f_32(self.estimatedTint, serializer);
  }

  @protected
  void sse_encode_bool(bool self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    serializer.buffer.putUint8(self ? 1 : 0);
  }

  @protected
  void sse_encode_box_autoadd_film_recipe(
      FilmRecipe self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_film_recipe(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_film_stock_id(
      FilmStockId self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_film_stock_id(self, serializer);
  }

  @protected
  void sse_encode_custom_lut_summary(
      CustomLutSummary self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_String(self.title, serializer);
    sse_encode_u_32(self.dimension, serializer);
    sse_encode_u_32(self.latticePoints, serializer);
    sse_encode_list_prim_f_32_strict(self.domainMin, serializer);
    sse_encode_list_prim_f_32_strict(self.domainMax, serializer);
  }

  @protected
  void sse_encode_developed_photo_result(
      DevelopedPhotoResult self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_32(self.width, serializer);
    sse_encode_u_32(self.height, serializer);
    sse_encode_list_prim_u_8_strict(self.jpegBytes, serializer);
    sse_encode_list_prim_u_8_strict(self.previewBmpBytes, serializer);
    sse_encode_list_prim_u_8_strict(self.ungradedBmpBytes, serializer);
    sse_encode_opt_list_prim_u_8_strict(self.dngBytes, serializer);
    sse_encode_frame_scopes(self.scopes, serializer);
    sse_encode_String(self.executionBackend, serializer);
    sse_encode_f_32(self.processingTimeMs, serializer);
  }

  @protected
  void sse_encode_engine_status_info(
      EngineStatusInfo self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_String(self.engineVersion, serializer);
    sse_encode_String(self.activeBackend, serializer);
    sse_encode_bool(self.gpuAccelerated, serializer);
    sse_encode_u_32(self.compiledKernelCount, serializer);
    sse_encode_u_32(self.filmStockCount, serializer);
    sse_encode_u_32(self.embeddedLutCount, serializer);
  }

  @protected
  void sse_encode_f_32(double self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    serializer.buffer.putFloat32(self);
  }

  @protected
  void sse_encode_film_recipe(FilmRecipe self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_bool(self.smartAwb, serializer);
    sse_encode_f_32(self.temperature, serializer);
    sse_encode_f_32(self.tint, serializer);
    sse_encode_bool(self.smartExposure, serializer);
    sse_encode_f_32(self.shadowLift, serializer);
    sse_encode_f_32(self.highlightRolloff, serializer);
    sse_encode_f_32(self.saturation, serializer);
    sse_encode_f_32(self.contrast, serializer);
    sse_encode_f_32(self.clarity, serializer);
    sse_encode_f_32(self.sharpening, serializer);
    sse_encode_f_32(self.denoiseChroma, serializer);
    sse_encode_f_32(self.denoiseLuma, serializer);
    sse_encode_f_32(self.facePriorityWeight, serializer);
    sse_encode_f_32(self.vignetteAmount, serializer);
    sse_encode_f_32(self.hdrIntensity, serializer);
    sse_encode_f_32(self.curvesMidpoint, serializer);
    sse_encode_f_32(self.lightLeakIntensity, serializer);
    sse_encode_f_32(self.halationAmount, serializer);
    sse_encode_f_32(self.grainAmount, serializer);
    sse_encode_f_32(self.grainRoughness, serializer);
    sse_encode_f_32(self.grainColorCorrelation, serializer);
    sse_encode_f_32(self.chromaticAberrationAmount, serializer);
    sse_encode_f_32(self.lensDistortionAmount, serializer);
    sse_encode_u_32(self.iso, serializer);
    sse_encode_u_64(self.exposureTimeNs, serializer);
    sse_encode_f_32(self.exposureCompensation, serializer);
    sse_encode_String(self.filmStock, serializer);
    sse_encode_list_prim_f_32_strict(self.colorMatrix, serializer);
    sse_encode_String(self.name, serializer);
    sse_encode_String(self.author, serializer);
    sse_encode_String(self.description, serializer);
    sse_encode_f_32(self.peakingSensitivity, serializer);
    sse_encode_i_32(self.peakingColor, serializer);
    sse_encode_bool(self.zebraStripesEnabled, serializer);
    sse_encode_bool(self.falseColorEnabled, serializer);
    sse_encode_bool(self.waveformEnabled, serializer);
    sse_encode_f_32(self.curvesToeR, serializer);
    sse_encode_f_32(self.curvesToeG, serializer);
    sse_encode_f_32(self.curvesToeB, serializer);
    sse_encode_f_32(self.curvesShoulderR, serializer);
    sse_encode_f_32(self.curvesShoulderG, serializer);
    sse_encode_f_32(self.curvesShoulderB, serializer);
    sse_encode_f_32(self.hslSatReds, serializer);
    sse_encode_f_32(self.hslSatOranges, serializer);
    sse_encode_f_32(self.hslSatYellows, serializer);
    sse_encode_f_32(self.hslSatGreens, serializer);
    sse_encode_f_32(self.hslSatCyans, serializer);
    sse_encode_f_32(self.hslSatBlues, serializer);
    sse_encode_f_32(self.hslSatPurples, serializer);
    sse_encode_f_32(self.hslSatMagentas, serializer);
    sse_encode_f_32(self.hslLumReds, serializer);
    sse_encode_f_32(self.hslLumOranges, serializer);
    sse_encode_f_32(self.hslLumYellows, serializer);
    sse_encode_f_32(self.hslLumGreens, serializer);
    sse_encode_f_32(self.hslLumCyans, serializer);
    sse_encode_f_32(self.hslLumBlues, serializer);
    sse_encode_f_32(self.hslLumPurples, serializer);
    sse_encode_f_32(self.hslLumMagentas, serializer);
    sse_encode_f_32(self.splitShadowHue, serializer);
    sse_encode_f_32(self.splitShadowSaturation, serializer);
    sse_encode_f_32(self.splitHighlightHue, serializer);
    sse_encode_f_32(self.splitHighlightSaturation, serializer);
    sse_encode_f_32(self.splitBalance, serializer);
    sse_encode_f_32(self.time, serializer);
    sse_encode_i_32(self.logMode, serializer);
    sse_encode_i_32(self.tonemapMode, serializer);
    sse_encode_f_32(self.blackLevel, serializer);
    sse_encode_i_32(self.isRaw, serializer);
    sse_encode_String(self.colorSpace, serializer);
    sse_encode_f_32(self.dpcThreshold, serializer);
    sse_encode_f_32(self.gicThreshold, serializer);
    sse_encode_f_32(self.lensShadingR, serializer);
    sse_encode_f_32(self.lensShadingG, serializer);
    sse_encode_f_32(self.lensShadingB, serializer);
    sse_encode_f_32(self.localTonemapStrength, serializer);
  }

  @protected
  void sse_encode_film_stock_category(
      FilmStockCategory self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_film_stock_id(FilmStockId self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_film_stock_preset(
      FilmStockPreset self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_film_stock_id(self.id, serializer);
    sse_encode_String(self.slug, serializer);
    sse_encode_String(self.name, serializer);
    sse_encode_String(self.code, serializer);
    sse_encode_String(self.tagline, serializer);
    sse_encode_film_stock_category(self.category, serializer);
    sse_encode_u_32(self.isoNative, serializer);
    sse_encode_String(self.characteristicSummary, serializer);
    sse_encode_u_32(self.accentHex, serializer);
    sse_encode_opt_String(self.lutAssetName, serializer);
    sse_encode_film_recipe(self.recipe, serializer);
  }

  @protected
  void sse_encode_frame_scopes(FrameScopes self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_list_prim_u_32_strict(self.lumaHistogram, serializer);
    sse_encode_list_prim_u_32_strict(self.redHistogram, serializer);
    sse_encode_list_prim_u_32_strict(self.greenHistogram, serializer);
    sse_encode_list_prim_u_32_strict(self.blueHistogram, serializer);
    sse_encode_list_waveform_column(self.waveformColumns, serializer);
    sse_encode_f_32(self.shadowClippingRatio, serializer);
    sse_encode_f_32(self.highlightClippingRatio, serializer);
    sse_encode_f_32(self.meanLumaIre, serializer);
    sse_encode_f_32(self.dynamicRangeStops, serializer);
    sse_encode_f_32(self.focusSharpnessScore, serializer);
    sse_encode_f_32(self.estimatedTemperatureK, serializer);
    sse_encode_f_32(self.estimatedTint, serializer);
  }

  @protected
  void sse_encode_i_32(int self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    serializer.buffer.putInt32(self);
  }

  @protected
  void sse_encode_list_film_stock_preset(
      List<FilmStockPreset> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    for (final item in self) {
      sse_encode_film_stock_preset(item, serializer);
    }
  }

  @protected
  void sse_encode_list_list_prim_u_8_strict(
      List<Uint8List> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    for (final item in self) {
      sse_encode_list_prim_u_8_strict(item, serializer);
    }
  }

  @protected
  void sse_encode_list_prim_f_32_strict(
      Float32List self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    serializer.buffer.putFloat32List(self);
  }

  @protected
  void sse_encode_list_prim_u_16_strict(
      Uint16List self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    serializer.buffer.putUint16List(self);
  }

  @protected
  void sse_encode_list_prim_u_32_strict(
      Uint32List self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    serializer.buffer.putUint32List(self);
  }

  @protected
  void sse_encode_list_prim_u_8_loose(
      List<int> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    serializer.buffer
        .putUint8List(self is Uint8List ? self : Uint8List.fromList(self));
  }

  @protected
  void sse_encode_list_prim_u_8_strict(
      Uint8List self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    serializer.buffer.putUint8List(self);
  }

  @protected
  void sse_encode_list_waveform_column(
      List<WaveformColumn> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    for (final item in self) {
      sse_encode_waveform_column(item, serializer);
    }
  }

  @protected
  void sse_encode_live_viewfinder_frame(
      LiveViewfinderFrame self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_32(self.width, serializer);
    sse_encode_u_32(self.height, serializer);
    sse_encode_list_prim_u_8_strict(self.gradedBmpBytes, serializer);
    sse_encode_list_prim_u_8_strict(self.ungradedBmpBytes, serializer);
    sse_encode_frame_scopes(self.scopes, serializer);
    sse_encode_String(self.executionBackend, serializer);
    sse_encode_f_32(self.processingTimeMs, serializer);
  }

  @protected
  void sse_encode_opt_String(String? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_String(self, serializer);
    }
  }

  @protected
  void sse_encode_opt_box_autoadd_film_stock_id(
      FilmStockId? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_box_autoadd_film_stock_id(self, serializer);
    }
  }

  @protected
  void sse_encode_opt_list_prim_u_8_strict(
      Uint8List? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_list_prim_u_8_strict(self, serializer);
    }
  }

  @protected
  void sse_encode_raw_metadata_info(
      RawMetadataInfo self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_String(self.make, serializer);
    sse_encode_String(self.model, serializer);
    sse_encode_u_32(self.width, serializer);
    sse_encode_u_32(self.height, serializer);
    sse_encode_String(self.cfaPattern, serializer);
    sse_encode_list_prim_f_32_strict(self.wbCoeffs, serializer);
    sse_encode_list_prim_u_16_strict(self.blackLevels, serializer);
    sse_encode_list_prim_u_16_strict(self.whiteLevels, serializer);
  }

  @protected
  void sse_encode_synthetic_scene_preset(
      SyntheticScenePreset self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_tone_curve_samples(
      ToneCurveSamples self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_list_prim_f_32_strict(self.xAxis, serializer);
    sse_encode_list_prim_f_32_strict(self.masterLuma, serializer);
    sse_encode_list_prim_f_32_strict(self.red, serializer);
    sse_encode_list_prim_f_32_strict(self.green, serializer);
    sse_encode_list_prim_f_32_strict(self.blue, serializer);
  }

  @protected
  void sse_encode_u_16(int self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    serializer.buffer.putUint16(self);
  }

  @protected
  void sse_encode_u_32(int self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    serializer.buffer.putUint32(self);
  }

  @protected
  void sse_encode_u_64(BigInt self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    serializer.buffer.putBigUint64(self);
  }

  @protected
  void sse_encode_u_8(int self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    serializer.buffer.putUint8(self);
  }

  @protected
  void sse_encode_unit(void self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
  }

  @protected
  void sse_encode_waveform_column(
      WaveformColumn self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.xNorm, serializer);
    sse_encode_f_32(self.minIre, serializer);
    sse_encode_f_32(self.p10Ire, serializer);
    sse_encode_f_32(self.medianIre, serializer);
    sse_encode_f_32(self.p90Ire, serializer);
    sse_encode_f_32(self.maxIre, serializer);
    sse_encode_f_32(self.meanRIre, serializer);
    sse_encode_f_32(self.meanGIre, serializer);
    sse_encode_f_32(self.meanBIre, serializer);
  }
}
