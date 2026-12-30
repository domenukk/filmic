// GENERATED PART FILE - DO NOT EDIT
// ignore_for_file: unused_import, unused_element, unnecessary_import, duplicate_ignore, invalid_use_of_internal_member, annotate_overrides, non_constant_identifier_names, curly_braces_in_flow_control_structures, prefer_const_literals_to_create_immutables, unused_field

part of 'frb_generated.dart';

abstract class RustLibApiImplDco4 extends RustLibApiImplDco3
    implements RustLibApi {
  RustLibApiImplDco4({
    required super.handler,
    required super.wire,
    required super.generalizedFrbRustBinding,
    required super.portManager,
  });

  @protected
  SpectralEnlargerConfig dco_decode_spectral_enlarger_config(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 10)
      throw Exception('unexpected arr length: expect 10 but see ${arr.length}');
    return SpectralEnlargerConfig(
      filterC: dco_decode_f_32(arr[0]),
      filterM: dco_decode_f_32(arr[1]),
      filterY: dco_decode_f_32(arr[2]),
      preflashEv: dco_decode_f_32(arr[3]),
      printExposureEv: dco_decode_f_32(arr[4]),
      developerExhaustion: dco_decode_f_32(arr[5]),
      negativeProfile: dco_decode_negative_emulsion_profile(arr[6]),
      printPaper: dco_decode_print_paper_profile(arr[7]),
      paperContrast: dco_decode_f_32(arr[8]),
      printGlare: dco_decode_f_32(arr[9]),
    );
  }

  @protected
  SpectralFilterShape dco_decode_spectral_filter_shape(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return SpectralFilterShape.values[raw as int];
  }

  @protected
  SpectralGlassFilter dco_decode_spectral_glass_filter(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return SpectralGlassFilter.values[raw as int];
  }

  @protected
  SplineControlPoint dco_decode_spline_control_point(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 2)
      throw Exception('unexpected arr length: expect 2 but see ${arr.length}');
    return SplineControlPoint(
      x: dco_decode_f_32(arr[0]),
      y: dco_decode_f_32(arr[1]),
    );
  }

  @protected
  SpotHealMode dco_decode_spot_heal_mode(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return SpotHealMode.values[raw as int];
  }

  @protected
  SpotHealOffsetSuggestion dco_decode_spot_heal_offset_suggestion(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 3)
      throw Exception('unexpected arr length: expect 3 but see ${arr.length}');
    return SpotHealOffsetSuggestion(
      sourceDx: dco_decode_f_32(arr[0]),
      sourceDy: dco_decode_f_32(arr[1]),
      matchError: dco_decode_f_32(arr[2]),
    );
  }

  @protected
  SpotHealStroke dco_decode_spot_heal_stroke(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 10)
      throw Exception('unexpected arr length: expect 10 but see ${arr.length}');
    return SpotHealStroke(
      startX: dco_decode_f_32(arr[0]),
      startY: dco_decode_f_32(arr[1]),
      endX: dco_decode_f_32(arr[2]),
      endY: dco_decode_f_32(arr[3]),
      radius: dco_decode_f_32(arr[4]),
      feather: dco_decode_f_32(arr[5]),
      sourceDx: dco_decode_f_32(arr[6]),
      sourceDy: dco_decode_f_32(arr[7]),
      opacity: dco_decode_f_32(arr[8]),
      mode: dco_decode_spot_heal_mode(arr[9]),
    );
  }

  @protected
  StabilizedExposureReadout dco_decode_stabilized_exposure_readout(
    dynamic raw,
  ) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 4)
      throw Exception('unexpected arr length: expect 4 but see ${arr.length}');
    return StabilizedExposureReadout(
      displayIso: dco_decode_u_32(arr[0]),
      displayShutterS: dco_decode_f_64(arr[1]),
      isoChanged: dco_decode_bool(arr[2]),
      shutterChanged: dco_decode_bool(arr[3]),
    );
  }

  @protected
  StockCatalogThumbnail dco_decode_stock_catalog_thumbnail(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 3)
      throw Exception('unexpected arr length: expect 3 but see ${arr.length}');
    return StockCatalogThumbnail(
      stockId: dco_decode_opt_box_autoadd_film_stock_id(arr[0]),
      key: dco_decode_String(arr[1]),
      bmpBytes: dco_decode_list_prim_u_8_strict(arr[2]),
    );
  }

  @protected
  SyntheticScenePreset dco_decode_synthetic_scene_preset(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return SyntheticScenePreset.values[raw as int];
  }

  @protected
  TargetedColorSlice dco_decode_targeted_color_slice(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 9)
      throw Exception('unexpected arr length: expect 9 but see ${arr.length}');
    return TargetedColorSlice(
      targetHueDeg: dco_decode_f_32(arr[0]),
      targetChroma: dco_decode_f_32(arr[1]),
      targetLightness: dco_decode_f_32(arr[2]),
      smoothnessDeg: dco_decode_f_32(arr[3]),
      hueShiftDeg: dco_decode_f_32(arr[4]),
      saturationDelta: dco_decode_f_32(arr[5]),
      lightnessDelta: dco_decode_f_32(arr[6]),
      uniformity: dco_decode_f_32(arr[7]),
      isolateRangePreview: dco_decode_bool(arr[8]),
    );
  }

  @protected
  ThinLensDofResult dco_decode_thin_lens_dof_result(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 5)
      throw Exception('unexpected arr length: expect 5 but see ${arr.length}');
    return ThinLensDofResult(
      nearLimitM: dco_decode_f_64(arr[0]),
      farLimitM: dco_decode_f_64(arr[1]),
      hyperfocalDistanceM: dco_decode_f_64(arr[2]),
      circleOfConfusionMm: dco_decode_f_64(arr[3]),
      isFarInfinite: dco_decode_bool(arr[4]),
    );
  }

  @protected
  TiffOrientation dco_decode_tiff_orientation(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return TiffOrientation.values[raw as int];
  }

  @protected
  ToneCurveSamples dco_decode_tone_curve_samples(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 5)
      throw Exception('unexpected arr length: expect 5 but see ${arr.length}');
    return ToneCurveSamples(
      xAxis: dco_decode_list_prim_f_32_strict(arr[0]),
      masterLuma: dco_decode_list_prim_f_32_strict(arr[1]),
      red: dco_decode_list_prim_f_32_strict(arr[2]),
      green: dco_decode_list_prim_f_32_strict(arr[3]),
      blue: dco_decode_list_prim_f_32_strict(arr[4]),
    );
  }

  @protected
  TonemapMode dco_decode_tonemap_mode(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return TonemapMode.values[raw as int];
  }

  @protected
  TrackedSubjectKind dco_decode_tracked_subject_kind(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return TrackedSubjectKind.values[raw as int];
  }

  @protected
  int dco_decode_u_16(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as int;
  }

  @protected
  int dco_decode_u_32(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as int;
  }

  @protected
  BigInt dco_decode_u_64(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dcoDecodeU64(raw);
  }

  @protected
  int dco_decode_u_8(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as int;
  }

  @protected
  void dco_decode_unit(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return;
  }

  @protected
  BigInt dco_decode_usize(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dcoDecodeU64(raw);
  }

  @protected
  ViewPoint dco_decode_view_point(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 2)
      throw Exception('unexpected arr length: expect 2 but see ${arr.length}');
    return ViewPoint(
      xNorm: dco_decode_f_32(arr[0]),
      yNorm: dco_decode_f_32(arr[1]),
    );
  }

  @protected
  ViewTransform dco_decode_view_transform(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 11)
      throw Exception('unexpected arr length: expect 11 but see ${arr.length}');
    return ViewTransform(
      viewportWidth: dco_decode_f_32(arr[0]),
      viewportHeight: dco_decode_f_32(arr[1]),
      sensorWidth: dco_decode_u_32(arr[2]),
      sensorHeight: dco_decode_u_32(arr[3]),
      fit: dco_decode_preview_fit(arr[4]),
      cropFactor: dco_decode_f_32(arr[5]),
      aspect: dco_decode_aspect_frame(arr[6]),
      sensorOrientationDegrees: dco_decode_i_32(arr[7]),
      lensFacing: dco_decode_lens_facing(arr[8]),
      captureOrientation: dco_decode_capture_orientation(arr[9]),
      regionHalfSizeNorm: dco_decode_f_32(arr[10]),
    );
  }

  @protected
  WaveformColumn dco_decode_waveform_column(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 9)
      throw Exception('unexpected arr length: expect 9 but see ${arr.length}');
    return WaveformColumn(
      xNorm: dco_decode_f_32(arr[0]),
      minIre: dco_decode_f_32(arr[1]),
      p10Ire: dco_decode_f_32(arr[2]),
      medianIre: dco_decode_f_32(arr[3]),
      p90Ire: dco_decode_f_32(arr[4]),
      maxIre: dco_decode_f_32(arr[5]),
      meanRIre: dco_decode_f_32(arr[6]),
      meanGIre: dco_decode_f_32(arr[7]),
      meanBIre: dco_decode_f_32(arr[8]),
    );
  }

  @protected
  WebAutoExposureAction dco_decode_web_auto_exposure_action(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return WebAutoExposureAction.values[raw as int];
  }

  @protected
  WebAutoExposureDecision dco_decode_web_auto_exposure_decision(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 8)
      throw Exception('unexpected arr length: expect 8 but see ${arr.length}');
    return WebAutoExposureDecision(
      action: dco_decode_web_auto_exposure_action(arr[0]),
      nextBoundedActive: dco_decode_bool(arr[1]),
      unclampedMeteredExposureNs: dco_decode_u_64(arr[2]),
      unclampedMeteredIso: dco_decode_u_32(arr[3]),
      targetExposureNs: dco_decode_u_64(arr[4]),
      targetIso: dco_decode_u_32(arr[5]),
      nextReferenceConvergedLumaY: dco_decode_f_64(arr[6]),
      canReleaseToContinuous: dco_decode_bool(arr[7]),
    );
  }

  @protected
  WebAutoExposureInput dco_decode_web_auto_exposure_input(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 14)
      throw Exception('unexpected arr length: expect 14 but see ${arr.length}');
    return WebAutoExposureInput(
      limits: dco_decode_auto_exposure_limits(arr[0]),
      effectiveFocalLengthMm: dco_decode_f_64(arr[1]),
      sensorMinExposureNs: dco_decode_u_64(arr[2]),
      sensorMaxExposureNs: dco_decode_u_64(arr[3]),
      sensorMinIso: dco_decode_u_32(arr[4]),
      sensorMaxIso: dco_decode_u_32(arr[5]),
      boundedActive: dco_decode_bool(arr[6]),
      meteredExposureNs: dco_decode_u_64(arr[7]),
      meteredIso: dco_decode_u_32(arr[8]),
      appliedClampedExposureNs: dco_decode_u_64(arr[9]),
      appliedClampedIso: dco_decode_u_32(arr[10]),
      referenceConvergedLumaY: dco_decode_f_64(arr[11]),
      measuredLumaY: dco_decode_opt_box_autoadd_f_64(arr[12]),
      hysteresisRatio: dco_decode_f_64(arr[13]),
    );
  }
}
