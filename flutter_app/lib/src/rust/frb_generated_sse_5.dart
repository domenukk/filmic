// GENERATED PART FILE - DO NOT EDIT
// ignore_for_file: unused_import, unused_element, unnecessary_import, duplicate_ignore, invalid_use_of_internal_member, annotate_overrides, non_constant_identifier_names, curly_braces_in_flow_control_structures, prefer_const_literals_to_create_immutables, unused_field

part of 'frb_generated.dart';

abstract class RustLibApiImplSse5 extends RustLibApiImplSse4
    implements RustLibApi {
  RustLibApiImplSse5({
    required super.handler,
    required super.wire,
    required super.generalizedFrbRustBinding,
    required super.portManager,
  });

  @protected
  QrScanDetection sse_decode_qr_scan_detection(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_payload = sse_decode_String(deserializer);
    var var_kind = sse_decode_qr_payload_kind(deserializer);
    var var_displayLabel = sse_decode_String(deserializer);
    var var_subtitle = sse_decode_String(deserializer);
    var var_recipeJson = sse_decode_opt_String(deserializer);
    var var_boundsNorm = sse_decode_f_32_array_4(deserializer);
    return QrScanDetection(
      payload: var_payload,
      kind: var_kind,
      displayLabel: var_displayLabel,
      subtitle: var_subtitle,
      recipeJson: var_recipeJson,
      boundsNorm: var_boundsNorm,
    );
  }

  @protected
  RangefinderPatchState sse_decode_rangefinder_patch_state(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_offsetNorm = sse_decode_f_32(deserializer);
    var var_currentSharpness = sse_decode_f_32(deserializer);
    var var_peakSharpness = sse_decode_f_32(deserializer);
    var var_aligned = sse_decode_bool(deserializer);
    return RangefinderPatchState(
      offsetNorm: var_offsetNorm,
      currentSharpness: var_currentSharpness,
      peakSharpness: var_peakSharpness,
      aligned: var_aligned,
    );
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
      whiteLevels: var_whiteLevels,
    );
  }

  @protected
  RecipeCopyCategory sse_decode_recipe_copy_category(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return RecipeCopyCategory.values[inner];
  }

  @protected
  RecipeInputDomain sse_decode_recipe_input_domain(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return RecipeInputDomain.values[inner];
  }

  @protected
  RecipeQrCardStyle sse_decode_recipe_qr_card_style(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return RecipeQrCardStyle.values[inner];
  }

  @protected
  (int, int) sse_decode_record_u_32_u_32(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_field0 = sse_decode_u_32(deserializer);
    var var_field1 = sse_decode_u_32(deserializer);
    return (var_field0, var_field1);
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
      authenticLeader: var_authenticLeader,
    );
  }

  @protected
  SampledPhotoColor sse_decode_sampled_photo_color(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_srgbR = sse_decode_u_8(deserializer);
    var var_srgbG = sse_decode_u_8(deserializer);
    var var_srgbB = sse_decode_u_8(deserializer);
    var var_hex = sse_decode_String(deserializer);
    var var_oklchL = sse_decode_f_32(deserializer);
    var var_oklchC = sse_decode_f_32(deserializer);
    var var_oklchHDeg = sse_decode_f_32(deserializer);
    var var_suggestedTemperatureK = sse_decode_f_32(deserializer);
    var var_suggestedTint = sse_decode_f_32(deserializer);
    return SampledPhotoColor(
      srgbR: var_srgbR,
      srgbG: var_srgbG,
      srgbB: var_srgbB,
      hex: var_hex,
      oklchL: var_oklchL,
      oklchC: var_oklchC,
      oklchHDeg: var_oklchHDeg,
      suggestedTemperatureK: var_suggestedTemperatureK,
      suggestedTint: var_suggestedTint,
    );
  }

  @protected
  SensorExposureCapabilities sse_decode_sensor_exposure_capabilities(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_minShutterS = sse_decode_f_64(deserializer);
    var var_maxShutterS = sse_decode_f_64(deserializer);
    var var_minIso = sse_decode_u_32(deserializer);
    var var_maxIso = sse_decode_u_32(deserializer);
    return SensorExposureCapabilities(
      minShutterS: var_minShutterS,
      maxShutterS: var_maxShutterS,
      minIso: var_minIso,
      maxIso: var_maxIso,
    );
  }

  @protected
  SensorLogMode sse_decode_sensor_log_mode(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return SensorLogMode.values[inner];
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
      normY: var_normY,
    );
  }

  @protected
  SolarizationMode sse_decode_solarization_mode(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return SolarizationMode.values[inner];
  }

  @protected
  SpectralCustomFilter sse_decode_spectral_custom_filter(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_shape = sse_decode_spectral_filter_shape(deserializer);
    var var_loNm = sse_decode_f_32(deserializer);
    var var_hiNm = sse_decode_f_32(deserializer);
    var var_loRollNm = sse_decode_f_32(deserializer);
    var var_hiRollNm = sse_decode_f_32(deserializer);
    var var_floor = sse_decode_f_32(deserializer);
    var var_strength = sse_decode_f_32(deserializer);
    var var_compensateExposure = sse_decode_bool(deserializer);
    return SpectralCustomFilter(
      shape: var_shape,
      loNm: var_loNm,
      hiNm: var_hiNm,
      loRollNm: var_loRollNm,
      hiRollNm: var_hiRollNm,
      floor: var_floor,
      strength: var_strength,
      compensateExposure: var_compensateExposure,
    );
  }

  @protected
  SpectralEmulsionMode sse_decode_spectral_emulsion_mode(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return SpectralEmulsionMode.values[inner];
  }

  @protected
  SpectralEnlargerConfig sse_decode_spectral_enlarger_config(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_filterC = sse_decode_f_32(deserializer);
    var var_filterM = sse_decode_f_32(deserializer);
    var var_filterY = sse_decode_f_32(deserializer);
    var var_preflashEv = sse_decode_f_32(deserializer);
    var var_printExposureEv = sse_decode_f_32(deserializer);
    var var_developerExhaustion = sse_decode_f_32(deserializer);
    var var_negativeProfile = sse_decode_negative_emulsion_profile(
      deserializer,
    );
    var var_printPaper = sse_decode_print_paper_profile(deserializer);
    var var_paperContrast = sse_decode_f_32(deserializer);
    var var_printGlare = sse_decode_f_32(deserializer);
    return SpectralEnlargerConfig(
      filterC: var_filterC,
      filterM: var_filterM,
      filterY: var_filterY,
      preflashEv: var_preflashEv,
      printExposureEv: var_printExposureEv,
      developerExhaustion: var_developerExhaustion,
      negativeProfile: var_negativeProfile,
      printPaper: var_printPaper,
      paperContrast: var_paperContrast,
      printGlare: var_printGlare,
    );
  }

  @protected
  SpectralFilterShape sse_decode_spectral_filter_shape(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return SpectralFilterShape.values[inner];
  }

  @protected
  SpectralGlassFilter sse_decode_spectral_glass_filter(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return SpectralGlassFilter.values[inner];
  }

  @protected
  SplineControlPoint sse_decode_spline_control_point(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_x = sse_decode_f_32(deserializer);
    var var_y = sse_decode_f_32(deserializer);
    return SplineControlPoint(x: var_x, y: var_y);
  }

  @protected
  SpotHealMode sse_decode_spot_heal_mode(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return SpotHealMode.values[inner];
  }

  @protected
  SpotHealOffsetSuggestion sse_decode_spot_heal_offset_suggestion(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_sourceDx = sse_decode_f_32(deserializer);
    var var_sourceDy = sse_decode_f_32(deserializer);
    var var_matchError = sse_decode_f_32(deserializer);
    return SpotHealOffsetSuggestion(
      sourceDx: var_sourceDx,
      sourceDy: var_sourceDy,
      matchError: var_matchError,
    );
  }

  @protected
  SpotHealStroke sse_decode_spot_heal_stroke(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_startX = sse_decode_f_32(deserializer);
    var var_startY = sse_decode_f_32(deserializer);
    var var_endX = sse_decode_f_32(deserializer);
    var var_endY = sse_decode_f_32(deserializer);
    var var_radius = sse_decode_f_32(deserializer);
    var var_feather = sse_decode_f_32(deserializer);
    var var_sourceDx = sse_decode_f_32(deserializer);
    var var_sourceDy = sse_decode_f_32(deserializer);
    var var_opacity = sse_decode_f_32(deserializer);
    var var_mode = sse_decode_spot_heal_mode(deserializer);
    return SpotHealStroke(
      startX: var_startX,
      startY: var_startY,
      endX: var_endX,
      endY: var_endY,
      radius: var_radius,
      feather: var_feather,
      sourceDx: var_sourceDx,
      sourceDy: var_sourceDy,
      opacity: var_opacity,
      mode: var_mode,
    );
  }

  @protected
  StabilizedExposureReadout sse_decode_stabilized_exposure_readout(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_displayIso = sse_decode_u_32(deserializer);
    var var_displayShutterS = sse_decode_f_64(deserializer);
    var var_isoChanged = sse_decode_bool(deserializer);
    var var_shutterChanged = sse_decode_bool(deserializer);
    return StabilizedExposureReadout(
      displayIso: var_displayIso,
      displayShutterS: var_displayShutterS,
      isoChanged: var_isoChanged,
      shutterChanged: var_shutterChanged,
    );
  }

  @protected
  StockCatalogThumbnail sse_decode_stock_catalog_thumbnail(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_stockId = sse_decode_opt_box_autoadd_film_stock_id(deserializer);
    var var_key = sse_decode_String(deserializer);
    var var_bmpBytes = sse_decode_list_prim_u_8_strict(deserializer);
    return StockCatalogThumbnail(
      stockId: var_stockId,
      key: var_key,
      bmpBytes: var_bmpBytes,
    );
  }

  @protected
  SyntheticScenePreset sse_decode_synthetic_scene_preset(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return SyntheticScenePreset.values[inner];
  }

  @protected
  TargetedColorSlice sse_decode_targeted_color_slice(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_targetHueDeg = sse_decode_f_32(deserializer);
    var var_targetChroma = sse_decode_f_32(deserializer);
    var var_targetLightness = sse_decode_f_32(deserializer);
    var var_smoothnessDeg = sse_decode_f_32(deserializer);
    var var_hueShiftDeg = sse_decode_f_32(deserializer);
    var var_saturationDelta = sse_decode_f_32(deserializer);
    var var_lightnessDelta = sse_decode_f_32(deserializer);
    var var_uniformity = sse_decode_f_32(deserializer);
    var var_isolateRangePreview = sse_decode_bool(deserializer);
    return TargetedColorSlice(
      targetHueDeg: var_targetHueDeg,
      targetChroma: var_targetChroma,
      targetLightness: var_targetLightness,
      smoothnessDeg: var_smoothnessDeg,
      hueShiftDeg: var_hueShiftDeg,
      saturationDelta: var_saturationDelta,
      lightnessDelta: var_lightnessDelta,
      uniformity: var_uniformity,
      isolateRangePreview: var_isolateRangePreview,
    );
  }

  @protected
  ThinLensDofResult sse_decode_thin_lens_dof_result(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_nearLimitM = sse_decode_f_64(deserializer);
    var var_farLimitM = sse_decode_f_64(deserializer);
    var var_hyperfocalDistanceM = sse_decode_f_64(deserializer);
    var var_circleOfConfusionMm = sse_decode_f_64(deserializer);
    var var_isFarInfinite = sse_decode_bool(deserializer);
    return ThinLensDofResult(
      nearLimitM: var_nearLimitM,
      farLimitM: var_farLimitM,
      hyperfocalDistanceM: var_hyperfocalDistanceM,
      circleOfConfusionMm: var_circleOfConfusionMm,
      isFarInfinite: var_isFarInfinite,
    );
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
      blue: var_blue,
    );
  }

  @protected
  TonemapMode sse_decode_tonemap_mode(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return TonemapMode.values[inner];
  }

  @protected
  TrackedSubjectKind sse_decode_tracked_subject_kind(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return TrackedSubjectKind.values[inner];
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
  BigInt sse_decode_usize(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return deserializer.buffer.getBigUint64();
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
      regionHalfSizeNorm: var_regionHalfSizeNorm,
    );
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
      meanBIre: var_meanBIre,
    );
  }

  @protected
  WebAutoExposureAction sse_decode_web_auto_exposure_action(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return WebAutoExposureAction.values[inner];
  }

  @protected
  WebAutoExposureDecision sse_decode_web_auto_exposure_decision(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_action = sse_decode_web_auto_exposure_action(deserializer);
    var var_nextBoundedActive = sse_decode_bool(deserializer);
    var var_unclampedMeteredExposureNs = sse_decode_u_64(deserializer);
    var var_unclampedMeteredIso = sse_decode_u_32(deserializer);
    var var_targetExposureNs = sse_decode_u_64(deserializer);
    var var_targetIso = sse_decode_u_32(deserializer);
    var var_nextReferenceConvergedLumaY = sse_decode_f_64(deserializer);
    var var_canReleaseToContinuous = sse_decode_bool(deserializer);
    return WebAutoExposureDecision(
      action: var_action,
      nextBoundedActive: var_nextBoundedActive,
      unclampedMeteredExposureNs: var_unclampedMeteredExposureNs,
      unclampedMeteredIso: var_unclampedMeteredIso,
      targetExposureNs: var_targetExposureNs,
      targetIso: var_targetIso,
      nextReferenceConvergedLumaY: var_nextReferenceConvergedLumaY,
      canReleaseToContinuous: var_canReleaseToContinuous,
    );
  }

  @protected
  WebAutoExposureInput sse_decode_web_auto_exposure_input(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_limits = sse_decode_auto_exposure_limits(deserializer);
    var var_effectiveFocalLengthMm = sse_decode_f_64(deserializer);
    var var_sensorMinExposureNs = sse_decode_u_64(deserializer);
    var var_sensorMaxExposureNs = sse_decode_u_64(deserializer);
    var var_sensorMinIso = sse_decode_u_32(deserializer);
    var var_sensorMaxIso = sse_decode_u_32(deserializer);
    var var_boundedActive = sse_decode_bool(deserializer);
    var var_meteredExposureNs = sse_decode_u_64(deserializer);
    var var_meteredIso = sse_decode_u_32(deserializer);
    var var_appliedClampedExposureNs = sse_decode_u_64(deserializer);
    var var_appliedClampedIso = sse_decode_u_32(deserializer);
    var var_referenceConvergedLumaY = sse_decode_f_64(deserializer);
    var var_measuredLumaY = sse_decode_opt_box_autoadd_f_64(deserializer);
    var var_hysteresisRatio = sse_decode_f_64(deserializer);
    return WebAutoExposureInput(
      limits: var_limits,
      effectiveFocalLengthMm: var_effectiveFocalLengthMm,
      sensorMinExposureNs: var_sensorMinExposureNs,
      sensorMaxExposureNs: var_sensorMaxExposureNs,
      sensorMinIso: var_sensorMinIso,
      sensorMaxIso: var_sensorMaxIso,
      boundedActive: var_boundedActive,
      meteredExposureNs: var_meteredExposureNs,
      meteredIso: var_meteredIso,
      appliedClampedExposureNs: var_appliedClampedExposureNs,
      appliedClampedIso: var_appliedClampedIso,
      referenceConvergedLumaY: var_referenceConvergedLumaY,
      measuredLumaY: var_measuredLumaY,
      hysteresisRatio: var_hysteresisRatio,
    );
  }
}
