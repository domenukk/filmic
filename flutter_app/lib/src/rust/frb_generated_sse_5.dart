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
  StabilizedExposureReadout sse_decode_stabilized_exposure_readout(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_displayIso = sse_decode_u_32(deserializer);
    var var_displayShutterS = sse_decode_f_64(deserializer);
    var var_isoChanged = sse_decode_bool(deserializer);
    var var_shutterChanged = sse_decode_bool(deserializer);
    return StabilizedExposureReadout(
        displayIso: var_displayIso,
        displayShutterS: var_displayShutterS,
        isoChanged: var_isoChanged,
        shutterChanged: var_shutterChanged);
  }

  @protected
  StockCatalogThumbnail sse_decode_stock_catalog_thumbnail(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_stockId = sse_decode_opt_box_autoadd_film_stock_id(deserializer);
    var var_key = sse_decode_String(deserializer);
    var var_bmpBytes = sse_decode_list_prim_u_8_strict(deserializer);
    return StockCatalogThumbnail(
        stockId: var_stockId, key: var_key, bmpBytes: var_bmpBytes);
  }

  @protected
  SyntheticScenePreset sse_decode_synthetic_scene_preset(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return SyntheticScenePreset.values[inner];
  }

  @protected
  TargetedColorSlice sse_decode_targeted_color_slice(
      SseDeserializer deserializer) {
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
        isolateRangePreview: var_isolateRangePreview);
  }

  @protected
  ThinLensDofResult sse_decode_thin_lens_dof_result(
      SseDeserializer deserializer) {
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
        isFarInfinite: var_isFarInfinite);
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
  TonemapMode sse_decode_tonemap_mode(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return TonemapMode.values[inner];
  }

  @protected
  TrackedSubjectKind sse_decode_tracked_subject_kind(
      SseDeserializer deserializer) {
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
        regionHalfSizeNorm: var_regionHalfSizeNorm);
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
  WebAutoExposureAction sse_decode_web_auto_exposure_action(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return WebAutoExposureAction.values[inner];
  }

  @protected
  WebAutoExposureDecision sse_decode_web_auto_exposure_decision(
      SseDeserializer deserializer) {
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
        canReleaseToContinuous: var_canReleaseToContinuous);
  }

  @protected
  WebAutoExposureInput sse_decode_web_auto_exposure_input(
      SseDeserializer deserializer) {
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
        hysteresisRatio: var_hysteresisRatio);
  }
}
