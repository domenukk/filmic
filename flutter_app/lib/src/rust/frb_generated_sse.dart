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
  AspectFrame sse_decode_aspect_frame(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return AspectFrame.values[inner];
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
  CaptureFinishing sse_decode_box_autoadd_capture_finishing(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_capture_finishing(deserializer));
  }

  @protected
  DevelopedFrameManifest sse_decode_box_autoadd_developed_frame_manifest(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_developed_frame_manifest(deserializer));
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
  FrameScopes sse_decode_box_autoadd_frame_scopes(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_frame_scopes(deserializer));
  }

  @protected
  GravityVector sse_decode_box_autoadd_gravity_vector(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_gravity_vector(deserializer));
  }

  @protected
  LensRoute sse_decode_box_autoadd_lens_route(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_lens_route(deserializer));
  }

  @protected
  RawMetadataInfo sse_decode_box_autoadd_raw_metadata_info(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_raw_metadata_info(deserializer));
  }

  @protected
  RollCharacter sse_decode_box_autoadd_roll_character(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_roll_character(deserializer));
  }

  @protected
  ViewPoint sse_decode_box_autoadd_view_point(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_view_point(deserializer));
  }

  @protected
  ViewTransform sse_decode_box_autoadd_view_transform(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_view_transform(deserializer));
  }

  @protected
  CaptureError sse_decode_capture_error(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_kind = sse_decode_capture_error_kind(deserializer);
    var var_detail = sse_decode_String(deserializer);
    return CaptureError(kind: var_kind, detail: var_detail);
  }

  @protected
  CaptureErrorKind sse_decode_capture_error_kind(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return CaptureErrorKind.values[inner];
  }

  @protected
  CaptureFinishing sse_decode_capture_finishing(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_framing = sse_decode_framing_spec(deserializer);
    var var_orientation = sse_decode_tiff_orientation(deserializer);
    var var_output = sse_decode_output_resolution(deserializer);
    return CaptureFinishing(
        framing: var_framing, orientation: var_orientation, output: var_output);
  }

  @protected
  CaptureOrientation sse_decode_capture_orientation(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return CaptureOrientation.values[inner];
  }

  @protected
  CaptureTier sse_decode_capture_tier(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return CaptureTier.values[inner];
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
  DevelopedCaptureFile sse_decode_developed_capture_file(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_outputJpegPath = sse_decode_String(deserializer);
    var var_outputDngPath = sse_decode_opt_String(deserializer);
    var var_previewJpegBytes = sse_decode_list_prim_u_8_strict(deserializer);
    var var_ungradedPreviewJpegBytes =
        sse_decode_list_prim_u_8_strict(deserializer);
    var var_tier = sse_decode_capture_tier(deserializer);
    var var_plan = sse_decode_finishing_plan(deserializer);
    var var_manifest = sse_decode_developed_frame_manifest(deserializer);
    return DevelopedCaptureFile(
        outputJpegPath: var_outputJpegPath,
        outputDngPath: var_outputDngPath,
        previewJpegBytes: var_previewJpegBytes,
        ungradedPreviewJpegBytes: var_ungradedPreviewJpegBytes,
        tier: var_tier,
        plan: var_plan,
        manifest: var_manifest);
  }

  @protected
  DevelopedFrameManifest sse_decode_developed_frame_manifest(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_formatVersion = sse_decode_u_32(deserializer);
    var var_width = sse_decode_u_32(deserializer);
    var var_height = sse_decode_u_32(deserializer);
    var var_executionBackend = sse_decode_String(deserializer);
    var var_processingTimeMs = sse_decode_f_32(deserializer);
    var var_scopes = sse_decode_frame_scopes(deserializer);
    var var_rawMetadata =
        sse_decode_opt_box_autoadd_raw_metadata_info(deserializer);
    return DevelopedFrameManifest(
        formatVersion: var_formatVersion,
        width: var_width,
        height: var_height,
        executionBackend: var_executionBackend,
        processingTimeMs: var_processingTimeMs,
        scopes: var_scopes,
        rawMetadata: var_rawMetadata);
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
  FilmExpiry sse_decode_film_expiry(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return FilmExpiry.values[inner];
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
    var var_monoContrastFilter = sse_decode_mono_contrast_filter(deserializer);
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
        localTonemapStrength: var_localTonemapStrength,
        monoContrastFilter: var_monoContrastFilter);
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
  FramingSpec sse_decode_framing_spec(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_cropFactor = sse_decode_f_32(deserializer);
    var var_aspect = sse_decode_aspect_frame(deserializer);
    return FramingSpec(cropFactor: var_cropFactor, aspect: var_aspect);
  }

  @protected
  GravitySource sse_decode_gravity_source(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return GravitySource.values[inner];
  }

  @protected
  GravityVector sse_decode_gravity_vector(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_x = sse_decode_f_32(deserializer);
    var var_y = sse_decode_f_32(deserializer);
    var var_z = sse_decode_f_32(deserializer);
    var var_source = sse_decode_gravity_source(deserializer);
    return GravityVector(x: var_x, y: var_y, z: var_z, source: var_source);
  }

  @protected
  HardwareLogSource sse_decode_hardware_log_source(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return HardwareLogSource.values[inner];
  }

  @protected
  int sse_decode_i_32(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return deserializer.buffer.getInt32();
  }

  @protected
  LensFacing sse_decode_lens_facing(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return LensFacing.values[inner];
  }

  @protected
  LensRoute sse_decode_lens_route(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_physicalCameraId = sse_decode_String(deserializer);
    var var_cropFactor = sse_decode_f_32(deserializer);
    var var_equivalentFocalMm = sse_decode_f_32(deserializer);
    var var_effectiveMegapixels = sse_decode_f_32(deserializer);
    return LensRoute(
        physicalCameraId: var_physicalCameraId,
        cropFactor: var_cropFactor,
        equivalentFocalMm: var_equivalentFocalMm,
        effectiveMegapixels: var_effectiveMegapixels);
  }

  @protected
  List<String> sse_decode_list_String(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    var len_ = sse_decode_i_32(deserializer);
    var ans_ = <String>[];
    for (var idx_ = 0; idx_ < len_; ++idx_) {
      ans_.add(sse_decode_String(deserializer));
    }
    return ans_;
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
  List<PhysicalCamera> sse_decode_list_physical_camera(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    var len_ = sse_decode_i_32(deserializer);
    var ans_ = <PhysicalCamera>[];
    for (var idx_ = 0; idx_ < len_; ++idx_) {
      ans_.add(sse_decode_physical_camera(deserializer));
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
  ManifestCodecError sse_decode_manifest_codec_error(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_kind = sse_decode_manifest_codec_error_kind(deserializer);
    var var_detail = sse_decode_String(deserializer);
    return ManifestCodecError(kind: var_kind, detail: var_detail);
  }

  @protected
  ManifestCodecErrorKind sse_decode_manifest_codec_error_kind(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return ManifestCodecErrorKind.values[inner];
  }

  @protected
  MonoContrastFilter sse_decode_mono_contrast_filter(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return MonoContrastFilter.values[inner];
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
  LensRoute? sse_decode_opt_box_autoadd_lens_route(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_lens_route(deserializer));
    } else {
      return null;
    }
  }

  @protected
  RawMetadataInfo? sse_decode_opt_box_autoadd_raw_metadata_info(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_raw_metadata_info(deserializer));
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
  OutputResolution sse_decode_output_resolution(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return OutputResolution.values[inner];
  }

  @protected
  PhysicalCamera sse_decode_physical_camera(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_cameraId = sse_decode_String(deserializer);
    var var_focalLengthMm = sse_decode_f_32(deserializer);
    var var_sensorWidthMm = sse_decode_f_32(deserializer);
    var var_sensorHeightMm = sse_decode_f_32(deserializer);
    var var_pixelWidth = sse_decode_u_32(deserializer);
    var var_pixelHeight = sse_decode_u_32(deserializer);
    return PhysicalCamera(
        cameraId: var_cameraId,
        focalLengthMm: var_focalLengthMm,
        sensorWidthMm: var_sensorWidthMm,
        sensorHeightMm: var_sensorHeightMm,
        pixelWidth: var_pixelWidth,
        pixelHeight: var_pixelHeight);
  }

  @protected
  PixelRect sse_decode_pixel_rect(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_x = sse_decode_u_32(deserializer);
    var var_y = sse_decode_u_32(deserializer);
    var var_width = sse_decode_u_32(deserializer);
    var var_height = sse_decode_u_32(deserializer);
    return PixelRect(x: var_x, y: var_y, width: var_width, height: var_height);
  }

  @protected
  PixelSize sse_decode_pixel_size(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_width = sse_decode_u_32(deserializer);
    var var_height = sse_decode_u_32(deserializer);
    return PixelSize(width: var_width, height: var_height);
  }

  @protected
  PreviewFit sse_decode_preview_fit(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return PreviewFit.values[inner];
  }

  @protected
  PushPull sse_decode_push_pull(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return PushPull.values[inner];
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
  RollCharacter sse_decode_roll_character(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_batchSeed = sse_decode_u_64(deserializer);
    var var_expiry = sse_decode_film_expiry(deserializer);
    var var_pushPull = sse_decode_push_pull(deserializer);
    var var_authenticLeader = sse_decode_bool(deserializer);
    return RollCharacter(
        batchSeed: var_batchSeed,
        expiry: var_expiry,
        pushPull: var_pushPull,
        authenticLeader: var_authenticLeader);
  }

  @protected
  SensorRegion sse_decode_sensor_region(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_left = sse_decode_u_32(deserializer);
    var var_top = sse_decode_u_32(deserializer);
    var var_right = sse_decode_u_32(deserializer);
    var var_bottom = sse_decode_u_32(deserializer);
    var var_centerX = sse_decode_u_32(deserializer);
    var var_centerY = sse_decode_u_32(deserializer);
    var var_normX = sse_decode_f_32(deserializer);
    var var_normY = sse_decode_f_32(deserializer);
    return SensorRegion(
        left: var_left,
        top: var_top,
        right: var_right,
        bottom: var_bottom,
        centerX: var_centerX,
        centerY: var_centerY,
        normX: var_normX,
        normY: var_normY);
  }

  @protected
  SyntheticScenePreset sse_decode_synthetic_scene_preset(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return SyntheticScenePreset.values[inner];
  }

  @protected
  TiffOrientation sse_decode_tiff_orientation(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return TiffOrientation.values[inner];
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
  ViewPoint sse_decode_view_point(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_xNorm = sse_decode_f_32(deserializer);
    var var_yNorm = sse_decode_f_32(deserializer);
    return ViewPoint(xNorm: var_xNorm, yNorm: var_yNorm);
  }

  @protected
  ViewTransform sse_decode_view_transform(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_viewportWidth = sse_decode_f_32(deserializer);
    var var_viewportHeight = sse_decode_f_32(deserializer);
    var var_sensorWidth = sse_decode_u_32(deserializer);
    var var_sensorHeight = sse_decode_u_32(deserializer);
    var var_fit = sse_decode_preview_fit(deserializer);
    var var_cropFactor = sse_decode_f_32(deserializer);
    var var_aspect = sse_decode_aspect_frame(deserializer);
    var var_sensorOrientationDegrees = sse_decode_i_32(deserializer);
    var var_lensFacing = sse_decode_lens_facing(deserializer);
    var var_captureOrientation = sse_decode_capture_orientation(deserializer);
    var var_regionHalfSizeNorm = sse_decode_f_32(deserializer);
    return ViewTransform(
        viewportWidth: var_viewportWidth,
        viewportHeight: var_viewportHeight,
        sensorWidth: var_sensorWidth,
        sensorHeight: var_sensorHeight,
        fit: var_fit,
        cropFactor: var_cropFactor,
        aspect: var_aspect,
        sensorOrientationDegrees: var_sensorOrientationDegrees,
        lensFacing: var_lensFacing,
        captureOrientation: var_captureOrientation,
        regionHalfSizeNorm: var_regionHalfSizeNorm);
  }
}
