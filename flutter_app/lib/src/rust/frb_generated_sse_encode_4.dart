// GENERATED PART FILE - DO NOT EDIT
// ignore_for_file: unused_import, unused_element, unnecessary_import, duplicate_ignore, invalid_use_of_internal_member, annotate_overrides, non_constant_identifier_names, curly_braces_in_flow_control_structures, prefer_const_literals_to_create_immutables, unused_field

part of 'frb_generated.dart';

abstract class RustLibApiImplSseEncode4 extends RustLibApiImplSseEncode3
    implements RustLibApi {
  RustLibApiImplSseEncode4({
    required super.handler,
    required super.wire,
    required super.generalizedFrbRustBinding,
    required super.portManager,
  });

  @protected
  void sse_encode_stock_catalog_thumbnail(
      StockCatalogThumbnail self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_opt_box_autoadd_film_stock_id(self.stockId, serializer);
    sse_encode_String(self.key, serializer);
    sse_encode_list_prim_u_8_strict(self.bmpBytes, serializer);
  }

  @protected
  void sse_encode_synthetic_scene_preset(
      SyntheticScenePreset self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_targeted_color_slice(
      TargetedColorSlice self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.targetHueDeg, serializer);
    sse_encode_f_32(self.targetChroma, serializer);
    sse_encode_f_32(self.targetLightness, serializer);
    sse_encode_f_32(self.smoothnessDeg, serializer);
    sse_encode_f_32(self.hueShiftDeg, serializer);
    sse_encode_f_32(self.saturationDelta, serializer);
    sse_encode_f_32(self.lightnessDelta, serializer);
    sse_encode_f_32(self.uniformity, serializer);
    sse_encode_bool(self.isolateRangePreview, serializer);
  }

  @protected
  void sse_encode_thin_lens_dof_result(
      ThinLensDofResult self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_64(self.nearLimitM, serializer);
    sse_encode_f_64(self.farLimitM, serializer);
    sse_encode_f_64(self.hyperfocalDistanceM, serializer);
    sse_encode_f_64(self.circleOfConfusionMm, serializer);
    sse_encode_bool(self.isFarInfinite, serializer);
  }

  @protected
  void sse_encode_tiff_orientation(
      TiffOrientation self, SseSerializer serializer) {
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
  void sse_encode_tonemap_mode(TonemapMode self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_tracked_subject_kind(
      TrackedSubjectKind self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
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
  void sse_encode_usize(BigInt self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    serializer.buffer.putBigUint64(self);
  }

  @protected
  void sse_encode_view_point(ViewPoint self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.xNorm, serializer);
    sse_encode_f_32(self.yNorm, serializer);
  }

  @protected
  void sse_encode_view_transform(ViewTransform self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.viewportWidth, serializer);
    sse_encode_f_32(self.viewportHeight, serializer);
    sse_encode_u_32(self.sensorWidth, serializer);
    sse_encode_u_32(self.sensorHeight, serializer);
    sse_encode_preview_fit(self.fit, serializer);
    sse_encode_f_32(self.cropFactor, serializer);
    sse_encode_aspect_frame(self.aspect, serializer);
    sse_encode_i_32(self.sensorOrientationDegrees, serializer);
    sse_encode_lens_facing(self.lensFacing, serializer);
    sse_encode_capture_orientation(self.captureOrientation, serializer);
    sse_encode_f_32(self.regionHalfSizeNorm, serializer);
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

  @protected
  void sse_encode_web_auto_exposure_action(
      WebAutoExposureAction self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_web_auto_exposure_decision(
      WebAutoExposureDecision self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_web_auto_exposure_action(self.action, serializer);
    sse_encode_bool(self.nextBoundedActive, serializer);
    sse_encode_u_64(self.unclampedMeteredExposureNs, serializer);
    sse_encode_u_32(self.unclampedMeteredIso, serializer);
    sse_encode_u_64(self.targetExposureNs, serializer);
    sse_encode_u_32(self.targetIso, serializer);
    sse_encode_f_64(self.nextReferenceConvergedLumaY, serializer);
    sse_encode_bool(self.canReleaseToContinuous, serializer);
  }

  @protected
  void sse_encode_web_auto_exposure_input(
      WebAutoExposureInput self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_auto_exposure_limits(self.limits, serializer);
    sse_encode_f_64(self.effectiveFocalLengthMm, serializer);
    sse_encode_u_64(self.sensorMinExposureNs, serializer);
    sse_encode_u_64(self.sensorMaxExposureNs, serializer);
    sse_encode_u_32(self.sensorMinIso, serializer);
    sse_encode_u_32(self.sensorMaxIso, serializer);
    sse_encode_bool(self.boundedActive, serializer);
    sse_encode_u_64(self.meteredExposureNs, serializer);
    sse_encode_u_32(self.meteredIso, serializer);
    sse_encode_u_64(self.appliedClampedExposureNs, serializer);
    sse_encode_u_32(self.appliedClampedIso, serializer);
    sse_encode_f_64(self.referenceConvergedLumaY, serializer);
    sse_encode_opt_box_autoadd_f_64(self.measuredLumaY, serializer);
    sse_encode_f_64(self.hysteresisRatio, serializer);
  }
}
