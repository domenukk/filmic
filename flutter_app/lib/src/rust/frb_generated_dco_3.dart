// GENERATED PART FILE - DO NOT EDIT
// ignore_for_file: unused_import, unused_element, unnecessary_import, duplicate_ignore, invalid_use_of_internal_member, annotate_overrides, non_constant_identifier_names, curly_braces_in_flow_control_structures, prefer_const_literals_to_create_immutables, unused_field

part of 'frb_generated.dart';

abstract class RustLibApiImplDco3 extends RustLibApiImplDco2
    implements RustLibApi {
  RustLibApiImplDco3({
    required super.handler,
    required super.wire,
    required super.generalizedFrbRustBinding,
    required super.portManager,
  });

  @protected
  List<int> dco_decode_list_prim_u_8_loose(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as List<int>;
  }

  @protected
  Uint8List dco_decode_list_prim_u_8_strict(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as Uint8List;
  }

  @protected
  List<RecipeCopyCategory> dco_decode_list_recipe_copy_category(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return (raw as List<dynamic>).map(dco_decode_recipe_copy_category).toList();
  }

  @protected
  List<SplineControlPoint> dco_decode_list_spline_control_point(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return (raw as List<dynamic>).map(dco_decode_spline_control_point).toList();
  }

  @protected
  List<SpotHealStroke> dco_decode_list_spot_heal_stroke(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return (raw as List<dynamic>).map(dco_decode_spot_heal_stroke).toList();
  }

  @protected
  List<StockCatalogThumbnail> dco_decode_list_stock_catalog_thumbnail(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return (raw as List<dynamic>)
        .map(dco_decode_stock_catalog_thumbnail)
        .toList();
  }

  @protected
  List<TargetedColorSlice> dco_decode_list_targeted_color_slice(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return (raw as List<dynamic>).map(dco_decode_targeted_color_slice).toList();
  }

  @protected
  List<WaveformColumn> dco_decode_list_waveform_column(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return (raw as List<dynamic>).map(dco_decode_waveform_column).toList();
  }

  @protected
  LiveViewfinderFrame dco_decode_live_viewfinder_frame(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 7)
      throw Exception('unexpected arr length: expect 7 but see ${arr.length}');
    return LiveViewfinderFrame(
      width: dco_decode_u_32(arr[0]),
      height: dco_decode_u_32(arr[1]),
      gradedBmpBytes: dco_decode_list_prim_u_8_strict(arr[2]),
      ungradedBmpBytes: dco_decode_list_prim_u_8_strict(arr[3]),
      scopes: dco_decode_frame_scopes(arr[4]),
      executionBackend: dco_decode_String(arr[5]),
      processingTimeMs: dco_decode_f_32(arr[6]),
    );
  }

  @protected
  LiveViewfinderFrameRequest dco_decode_live_viewfinder_frame_request(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 10)
      throw Exception('unexpected arr length: expect 10 but see ${arr.length}');
    return LiveViewfinderFrameRequest(
      scene: dco_decode_synthetic_scene_preset(arr[0]),
      width: dco_decode_u_32(arr[1]),
      height: dco_decode_u_32(arr[2]),
      recipe: dco_decode_film_recipe(arr[3]),
      stockId: dco_decode_opt_box_autoadd_film_stock_id(arr[4]),
      iso: dco_decode_u_32(arr[5]),
      shutterSpeedS: dco_decode_f_32(arr[6]),
      focusDistanceM: dco_decode_f_32(arr[7]),
      timeSec: dco_decode_f_32(arr[8]),
      useBayerRawPipeline: dco_decode_bool(arr[9]),
    );
  }

  @protected
  LocalAdjustmentLayer dco_decode_local_adjustment_layer(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 27)
      throw Exception('unexpected arr length: expect 27 but see ${arr.length}');
    return LocalAdjustmentLayer(
      enabled: dco_decode_bool(arr[0]),
      kind: dco_decode_local_mask_kind(arr[1]),
      opacity: dco_decode_f_32(arr[2]),
      invert: dco_decode_bool(arr[3]),
      showMaskOverlay: dco_decode_bool(arr[4]),
      feather: dco_decode_f_32(arr[5]),
      selectivity: dco_decode_f_32(arr[6]),
      startX: dco_decode_f_32(arr[7]),
      startY: dco_decode_f_32(arr[8]),
      endX: dco_decode_f_32(arr[9]),
      endY: dco_decode_f_32(arr[10]),
      centerX: dco_decode_f_32(arr[11]),
      centerY: dco_decode_f_32(arr[12]),
      radiusX: dco_decode_f_32(arr[13]),
      radiusY: dco_decode_f_32(arr[14]),
      lumaMin: dco_decode_f_32(arr[15]),
      lumaMax: dco_decode_f_32(arr[16]),
      seeds: dco_decode_list_magic_mask_seed(arr[17]),
      exposureEv: dco_decode_f_32(arr[18]),
      contrast: dco_decode_f_32(arr[19]),
      highlights: dco_decode_f_32(arr[20]),
      shadows: dco_decode_f_32(arr[21]),
      tempShift: dco_decode_f_32(arr[22]),
      tintShift: dco_decode_f_32(arr[23]),
      saturation: dco_decode_f_32(arr[24]),
      clarity: dco_decode_f_32(arr[25]),
      dehaze: dco_decode_f_32(arr[26]),
    );
  }

  @protected
  LocalContrastMode dco_decode_local_contrast_mode(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return LocalContrastMode.values[raw as int];
  }

  @protected
  LocalLaplacianConfig dco_decode_local_laplacian_config(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 6)
      throw Exception('unexpected arr length: expect 6 but see ${arr.length}');
    return LocalLaplacianConfig(
      detailFine: dco_decode_f_32(arr[0]),
      detailMedium: dco_decode_f_32(arr[1]),
      detailCoarse: dco_decode_f_32(arr[2]),
      edgeSigma: dco_decode_f_32(arr[3]),
      shadowLift: dco_decode_f_32(arr[4]),
      highlightPull: dco_decode_f_32(arr[5]),
    );
  }

  @protected
  LocalMaskKind dco_decode_local_mask_kind(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return LocalMaskKind.values[raw as int];
  }

  @protected
  LoupeRoiCropResult dco_decode_loupe_roi_crop_result(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 5)
      throw Exception('unexpected arr length: expect 5 but see ${arr.length}');
    return LoupeRoiCropResult(
      width: dco_decode_u_32(arr[0]),
      height: dco_decode_u_32(arr[1]),
      fullWidth: dco_decode_u_32(arr[2]),
      fullHeight: dco_decode_u_32(arr[3]),
      bmpBytes: dco_decode_list_prim_u_8_strict(arr[4]),
    );
  }

  @protected
  LutHeaderProfile dco_decode_lut_header_profile(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return LutHeaderProfile.values[raw as int];
  }

  @protected
  LutInputSpace dco_decode_lut_input_space(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return LutInputSpace.values[raw as int];
  }

  @protected
  MagicMaskSeed dco_decode_magic_mask_seed(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 3)
      throw Exception('unexpected arr length: expect 3 but see ${arr.length}');
    return MagicMaskSeed(
      x: dco_decode_f_32(arr[0]),
      y: dco_decode_f_32(arr[1]),
      isPositive: dco_decode_bool(arr[2]),
    );
  }

  @protected
  ManifestCodecError dco_decode_manifest_codec_error(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 2)
      throw Exception('unexpected arr length: expect 2 but see ${arr.length}');
    return ManifestCodecError(
      kind: dco_decode_manifest_codec_error_kind(arr[0]),
      detail: dco_decode_String(arr[1]),
    );
  }

  @protected
  ManifestCodecErrorKind dco_decode_manifest_codec_error_kind(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return ManifestCodecErrorKind.values[raw as int];
  }

  @protected
  MeteredExposureInput dco_decode_metered_exposure_input(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 3)
      throw Exception('unexpected arr length: expect 3 but see ${arr.length}');
    return MeteredExposureInput(
      shutterS: dco_decode_f_64(arr[0]),
      iso: dco_decode_u_32(arr[1]),
      focalLengthMm: dco_decode_f_32(arr[2]),
    );
  }

  @protected
  ModifierBlendMode dco_decode_modifier_blend_mode(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return ModifierBlendMode.values[raw as int];
  }

  @protected
  ModifierKind dco_decode_modifier_kind(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return ModifierKind.values[raw as int];
  }

  @protected
  ModifierMediaSupport dco_decode_modifier_media_support(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return ModifierMediaSupport.values[raw as int];
  }

  @protected
  ModifierStageScope dco_decode_modifier_stage_scope(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return ModifierStageScope.values[raw as int];
  }

  @protected
  MonitoringOverlays dco_decode_monitoring_overlays(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 3)
      throw Exception('unexpected arr length: expect 3 but see ${arr.length}');
    return MonitoringOverlays(
      zebraStripesEnabled: dco_decode_bool(arr[0]),
      falseColorEnabled: dco_decode_bool(arr[1]),
      waveformEnabled: dco_decode_bool(arr[2]),
    );
  }

  @protected
  MonoContrastFilter dco_decode_mono_contrast_filter(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return MonoContrastFilter.values[raw as int];
  }

  @protected
  MultiExposureBlendMode dco_decode_multi_exposure_blend_mode(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return MultiExposureBlendMode.values[raw as int];
  }

  @protected
  NegativeDevelopState dco_decode_negative_develop_state(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 47)
      throw Exception('unexpected arr length: expect 47 but see ${arr.length}');
    return NegativeDevelopState(
      iso: dco_decode_u_32(arr[0]),
      exposureTimeNs: dco_decode_u_64(arr[1]),
      blackLevel: dco_decode_f_32(arr[2]),
      dpcThreshold: dco_decode_f_32(arr[3]),
      gicThreshold: dco_decode_f_32(arr[4]),
      highlightReconstruct: dco_decode_highlight_reconstruct_config(arr[5]),
      lensShadingR: dco_decode_f_32(arr[6]),
      lensShadingG: dco_decode_f_32(arr[7]),
      lensShadingB: dco_decode_f_32(arr[8]),
      facePriorityWeight: dco_decode_f_32(arr[9]),
      time: dco_decode_f_32(arr[10]),
      logMode: dco_decode_sensor_log_mode(arr[11]),
      isRaw: dco_decode_recipe_input_domain(arr[12]),
      colorSpace: dco_decode_output_color_space(arr[13]),
      negativeScanInversion: dco_decode_bool(arr[14]),
      negativeScanConfig:
          dco_decode_opt_box_autoadd_negative_scan_config(arr[15]),
      smartAwb: dco_decode_bool(arr[16]),
      temperature: dco_decode_f_32(arr[17]),
      tint: dco_decode_f_32(arr[18]),
      smartExposure: dco_decode_bool(arr[19]),
      exposureCompensation: dco_decode_f_32(arr[20]),
      shadowLift: dco_decode_f_32(arr[21]),
      highlightRolloff: dco_decode_f_32(arr[22]),
      hdrIntensity: dco_decode_f_32(arr[23]),
      localTonemapStrength: dco_decode_f_32(arr[24]),
      denoiseLuma: dco_decode_f_32(arr[25]),
      denoiseChroma: dco_decode_f_32(arr[26]),
      sharpening: dco_decode_f_32(arr[27]),
      captureSharpening: dco_decode_f_32(arr[28]),
      defringeAmount: dco_decode_f_32(arr[29]),
      moireSuppression: dco_decode_f_32(arr[30]),
      chromaticAberrationAmount: dco_decode_f_32(arr[31]),
      lensDistortionAmount: dco_decode_f_32(arr[32]),
      lensDistortionK2: dco_decode_f_32(arr[33]),
      lensCorrection: dco_decode_lens_correction_mode(arr[34]),
      framingMask: dco_decode_framing_aspect_ratio(arr[35]),
      framingMaskMode: dco_decode_framing_mask_opacity(arr[36]),
      desqueezeRatio: dco_decode_anamorphic_desqueeze(arr[37]),
      horizonRollDeg: dco_decode_f_32(arr[38]),
      keystonePitch: dco_decode_f_32(arr[39]),
      keystoneYaw: dco_decode_f_32(arr[40]),
      peakingSensitivity: dco_decode_f_32(arr[41]),
      peakingColor: dco_decode_focus_peaking_color(arr[42]),
      overlays: dco_decode_monitoring_overlays(arr[43]),
      spotHeals: dco_decode_list_spot_heal_stroke(arr[44]),
      localLayers: dco_decode_list_local_adjustment_layer(arr[45]),
      colorSlices: dco_decode_list_targeted_color_slice(arr[46]),
    );
  }

  @protected
  NegativeEmulsionProfile dco_decode_negative_emulsion_profile(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return NegativeEmulsionProfile.values[raw as int];
  }

  @protected
  NegativeScanConfig dco_decode_negative_scan_config(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 8)
      throw Exception('unexpected arr length: expect 8 but see ${arr.length}');
    return NegativeScanConfig(
      enabled: dco_decode_bool(arr[0]),
      dminRgb: dco_decode_f_32_array_3(arr[1]),
      densityOffset: dco_decode_f_32(arr[2]),
      dMax: dco_decode_f_32(arr[3]),
      paperGamma: dco_decode_f_32(arr[4]),
      printExposure: dco_decode_f_32(arr[5]),
      paperToe: dco_decode_f_32(arr[6]),
      paperShoulder: dco_decode_f_32(arr[7]),
    );
  }

  @protected
  String? dco_decode_opt_String(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null ? null : dco_decode_String(raw);
  }

  @protected
  ArchivalDngReport? dco_decode_opt_box_autoadd_archival_dng_report(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null ? null : dco_decode_box_autoadd_archival_dng_report(raw);
  }

  @protected
  CaptureTimestamp? dco_decode_opt_box_autoadd_capture_timestamp(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null ? null : dco_decode_box_autoadd_capture_timestamp(raw);
  }

  @protected
  ColorCurvesConfig? dco_decode_opt_box_autoadd_color_curves_config(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null ? null : dco_decode_box_autoadd_color_curves_config(raw);
  }

  @protected
  double? dco_decode_opt_box_autoadd_f_32(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null ? null : dco_decode_box_autoadd_f_32(raw);
  }

  @protected
  double? dco_decode_opt_box_autoadd_f_64(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null ? null : dco_decode_box_autoadd_f_64(raw);
  }

  @protected
  FilmRecipe? dco_decode_opt_box_autoadd_film_recipe(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null ? null : dco_decode_box_autoadd_film_recipe(raw);
  }

  @protected
  FilmStockId? dco_decode_opt_box_autoadd_film_stock_id(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null ? null : dco_decode_box_autoadd_film_stock_id(raw);
  }

  @protected
  FrameScopes? dco_decode_opt_box_autoadd_frame_scopes(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null ? null : dco_decode_box_autoadd_frame_scopes(raw);
  }

  @protected
  FrbLutExportQaSummary? dco_decode_opt_box_autoadd_frb_lut_export_qa_summary(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null
        ? null
        : dco_decode_box_autoadd_frb_lut_export_qa_summary(raw);
  }

  @protected
  FreeformSplineCurve? dco_decode_opt_box_autoadd_freeform_spline_curve(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null
        ? null
        : dco_decode_box_autoadd_freeform_spline_curve(raw);
  }

  @protected
  GpsCoordinates? dco_decode_opt_box_autoadd_gps_coordinates(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null ? null : dco_decode_box_autoadd_gps_coordinates(raw);
  }

  @protected
  GraduatedNdRecipe? dco_decode_opt_box_autoadd_graduated_nd_recipe(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null ? null : dco_decode_box_autoadd_graduated_nd_recipe(raw);
  }

  @protected
  LensRoute? dco_decode_opt_box_autoadd_lens_route(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null ? null : dco_decode_box_autoadd_lens_route(raw);
  }

  @protected
  LocalLaplacianConfig? dco_decode_opt_box_autoadd_local_laplacian_config(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null
        ? null
        : dco_decode_box_autoadd_local_laplacian_config(raw);
  }

  @protected
  NegativeScanConfig? dco_decode_opt_box_autoadd_negative_scan_config(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null
        ? null
        : dco_decode_box_autoadd_negative_scan_config(raw);
  }

  @protected
  PreviewExposureMatch? dco_decode_opt_box_autoadd_preview_exposure_match(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null
        ? null
        : dco_decode_box_autoadd_preview_exposure_match(raw);
  }

  @protected
  QrScanDetection? dco_decode_opt_box_autoadd_qr_scan_detection(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null ? null : dco_decode_box_autoadd_qr_scan_detection(raw);
  }

  @protected
  RawMetadataInfo? dco_decode_opt_box_autoadd_raw_metadata_info(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null ? null : dco_decode_box_autoadd_raw_metadata_info(raw);
  }

  @protected
  SpectralCustomFilter? dco_decode_opt_box_autoadd_spectral_custom_filter(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null
        ? null
        : dco_decode_box_autoadd_spectral_custom_filter(raw);
  }

  @protected
  SpectralEnlargerConfig? dco_decode_opt_box_autoadd_spectral_enlarger_config(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null
        ? null
        : dco_decode_box_autoadd_spectral_enlarger_config(raw);
  }

  @protected
  int? dco_decode_opt_box_autoadd_u_32(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null ? null : dco_decode_box_autoadd_u_32(raw);
  }

  @protected
  BigInt? dco_decode_opt_box_autoadd_u_64(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null ? null : dco_decode_box_autoadd_u_64(raw);
  }

  @protected
  F32Array8? dco_decode_opt_f_32_array_8(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null ? null : dco_decode_f_32_array_8(raw);
  }

  @protected
  Uint8List? dco_decode_opt_list_prim_u_8_strict(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null ? null : dco_decode_list_prim_u_8_strict(raw);
  }

  @protected
  OpticalMistProfile dco_decode_optical_mist_profile(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return OpticalMistProfile.values[raw as int];
  }

  @protected
  OutputColorSpace dco_decode_output_color_space(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return OutputColorSpace.values[raw as int];
  }

  @protected
  OutputResolution dco_decode_output_resolution(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return OutputResolution.values[raw as int];
  }

  @protected
  ParsedPhotoExifInfo dco_decode_parsed_photo_exif_info(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 11)
      throw Exception('unexpected arr length: expect 11 but see ${arr.length}');
    return ParsedPhotoExifInfo(
      make: dco_decode_opt_String(arr[0]),
      model: dco_decode_opt_String(arr[1]),
      lensModel: dco_decode_opt_String(arr[2]),
      apertureFNumber: dco_decode_opt_box_autoadd_f_64(arr[3]),
      iso: dco_decode_opt_box_autoadd_u_32(arr[4]),
      shutterSpeedS: dco_decode_opt_box_autoadd_f_64(arr[5]),
      focalLengthMm: dco_decode_opt_box_autoadd_f_64(arr[6]),
      focalLength35MmEquiv: dco_decode_opt_box_autoadd_f_64(arr[7]),
      effectiveFocalLengthMm: dco_decode_opt_box_autoadd_f_64(arr[8]),
      captureTimestamp: dco_decode_opt_box_autoadd_capture_timestamp(arr[9]),
      gps: dco_decode_opt_box_autoadd_gps_coordinates(arr[10]),
    );
  }

  @protected
  PhotoAutoSolveOutcome dco_decode_photo_auto_solve_outcome(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 3)
      throw Exception('unexpected arr length: expect 3 but see ${arr.length}');
    return PhotoAutoSolveOutcome(
      document: dco_decode_frb_photo_edit_document(arr[0]),
      compiledRecipe: dco_decode_film_recipe(arr[1]),
      result: dco_decode_auto_solve_result(arr[2]),
    );
  }

  @protected
  PhotoDeliveryFormat dco_decode_photo_delivery_format(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return PhotoDeliveryFormat.values[raw as int];
  }

  @protected
  PhotoFrameSpec dco_decode_photo_frame_spec(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 11)
      throw Exception('unexpected arr length: expect 11 but see ${arr.length}');
    return PhotoFrameSpec(
      style: dco_decode_photo_frame_style(arr[0]),
      filmSimulation: dco_decode_String(arr[1]),
      stockCode: dco_decode_String(arr[2]),
      focalLengthMm: dco_decode_f_32(arr[3]),
      apertureFNumber: dco_decode_f_32(arr[4]),
      shutterSpeedS: dco_decode_f_64(arr[5]),
      iso: dco_decode_u_32(arr[6]),
      captionLabel: dco_decode_String(arr[7]),
      showFilmSimulation: dco_decode_bool(arr[8]),
      showExposureMetadata: dco_decode_bool(arr[9]),
      showCaptionLabel: dco_decode_bool(arr[10]),
    );
  }

  @protected
  PhotoFrameStyle dco_decode_photo_frame_style(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return PhotoFrameStyle.values[raw as int];
  }

  @protected
  PhotoMetadataRestampRequest dco_decode_photo_metadata_restamp_request(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 13)
      throw Exception('unexpected arr length: expect 13 but see ${arr.length}');
    return PhotoMetadataRestampRequest(
      make: dco_decode_String(arr[0]),
      model: dco_decode_String(arr[1]),
      lensModel: dco_decode_String(arr[2]),
      shutterSpeedS: dco_decode_f_64(arr[3]),
      iso: dco_decode_u_32(arr[4]),
      focalLengthMm: dco_decode_f_32(arr[5]),
      focalLength35MmEquiv: dco_decode_u_16(arr[6]),
      apertureFNumber: dco_decode_opt_box_autoadd_f_64(arr[7]),
      captureTimestamp: dco_decode_opt_box_autoadd_capture_timestamp(arr[8]),
      gps: dco_decode_opt_box_autoadd_gps_coordinates(arr[9]),
      userCaption: dco_decode_opt_String(arr[10]),
      recipe: dco_decode_film_recipe(arr[11]),
      stockId: dco_decode_opt_box_autoadd_film_stock_id(arr[12]),
    );
  }

  @protected
  PhysicalCamera dco_decode_physical_camera(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 6)
      throw Exception('unexpected arr length: expect 6 but see ${arr.length}');
    return PhysicalCamera(
      cameraId: dco_decode_String(arr[0]),
      focalLengthMm: dco_decode_f_32(arr[1]),
      sensorWidthMm: dco_decode_f_32(arr[2]),
      sensorHeightMm: dco_decode_f_32(arr[3]),
      pixelWidth: dco_decode_u_32(arr[4]),
      pixelHeight: dco_decode_u_32(arr[5]),
    );
  }

  @protected
  PixelRect dco_decode_pixel_rect(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 4)
      throw Exception('unexpected arr length: expect 4 but see ${arr.length}');
    return PixelRect(
      x: dco_decode_u_32(arr[0]),
      y: dco_decode_u_32(arr[1]),
      width: dco_decode_u_32(arr[2]),
      height: dco_decode_u_32(arr[3]),
    );
  }

  @protected
  PixelSize dco_decode_pixel_size(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 2)
      throw Exception('unexpected arr length: expect 2 but see ${arr.length}');
    return PixelSize(
      width: dco_decode_u_32(arr[0]),
      height: dco_decode_u_32(arr[1]),
    );
  }

  @protected
  PreviewExposureMatch dco_decode_preview_exposure_match(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 3)
      throw Exception('unexpected arr length: expect 3 but see ${arr.length}');
    return PreviewExposureMatch(
      targetMeanLumaIre: dco_decode_f_32(arr[0]),
      previewRecipeOffsetEv: dco_decode_f_32(arr[1]),
      targetLumaStdIre: dco_decode_opt_box_autoadd_f_32(arr[2]),
    );
  }

  @protected
  PreviewFit dco_decode_preview_fit(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return PreviewFit.values[raw as int];
  }

  @protected
  PrintPaperProfile dco_decode_print_paper_profile(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return PrintPaperProfile.values[raw as int];
  }

  @protected
  PushPull dco_decode_push_pull(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return PushPull.values[raw as int];
  }

  @protected
  QrMatrix dco_decode_qr_matrix(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 2)
      throw Exception('unexpected arr length: expect 2 but see ${arr.length}');
    return QrMatrix(
      width: dco_decode_u_32(arr[0]),
      modules: dco_decode_list_prim_u_8_strict(arr[1]),
    );
  }

  @protected
  QrPayloadKind dco_decode_qr_payload_kind(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return QrPayloadKind.values[raw as int];
  }

  @protected
  QrScanDetection dco_decode_qr_scan_detection(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 6)
      throw Exception('unexpected arr length: expect 6 but see ${arr.length}');
    return QrScanDetection(
      payload: dco_decode_String(arr[0]),
      kind: dco_decode_qr_payload_kind(arr[1]),
      displayLabel: dco_decode_String(arr[2]),
      subtitle: dco_decode_String(arr[3]),
      recipeJson: dco_decode_opt_String(arr[4]),
      boundsNorm: dco_decode_f_32_array_4(arr[5]),
    );
  }

  @protected
  RangefinderPatchState dco_decode_rangefinder_patch_state(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 4)
      throw Exception('unexpected arr length: expect 4 but see ${arr.length}');
    return RangefinderPatchState(
      offsetNorm: dco_decode_f_32(arr[0]),
      currentSharpness: dco_decode_f_32(arr[1]),
      peakSharpness: dco_decode_f_32(arr[2]),
      aligned: dco_decode_bool(arr[3]),
    );
  }

  @protected
  RawMetadataInfo dco_decode_raw_metadata_info(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 8)
      throw Exception('unexpected arr length: expect 8 but see ${arr.length}');
    return RawMetadataInfo(
      make: dco_decode_String(arr[0]),
      model: dco_decode_String(arr[1]),
      width: dco_decode_u_32(arr[2]),
      height: dco_decode_u_32(arr[3]),
      cfaPattern: dco_decode_String(arr[4]),
      wbCoeffs: dco_decode_list_prim_f_32_strict(arr[5]),
      blackLevels: dco_decode_list_prim_u_16_strict(arr[6]),
      whiteLevels: dco_decode_list_prim_u_16_strict(arr[7]),
    );
  }

  @protected
  RecipeCopyCategory dco_decode_recipe_copy_category(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return RecipeCopyCategory.values[raw as int];
  }

  @protected
  RecipeInputDomain dco_decode_recipe_input_domain(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return RecipeInputDomain.values[raw as int];
  }

  @protected
  RecipeQrCardStyle dco_decode_recipe_qr_card_style(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return RecipeQrCardStyle.values[raw as int];
  }

  @protected
  (int, int) dco_decode_record_u_32_u_32(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 2) {
      throw Exception('Expected 2 elements, got ${arr.length}');
    }
    return (
      dco_decode_u_32(arr[0]),
      dco_decode_u_32(arr[1]),
    );
  }

  @protected
  RollCharacter dco_decode_roll_character(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 4)
      throw Exception('unexpected arr length: expect 4 but see ${arr.length}');
    return RollCharacter(
      batchSeed: dco_decode_u_64(arr[0]),
      expiry: dco_decode_film_expiry(arr[1]),
      pushPull: dco_decode_push_pull(arr[2]),
      authenticLeader: dco_decode_bool(arr[3]),
    );
  }

  @protected
  SampledPhotoColor dco_decode_sampled_photo_color(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 9)
      throw Exception('unexpected arr length: expect 9 but see ${arr.length}');
    return SampledPhotoColor(
      srgbR: dco_decode_u_8(arr[0]),
      srgbG: dco_decode_u_8(arr[1]),
      srgbB: dco_decode_u_8(arr[2]),
      hex: dco_decode_String(arr[3]),
      oklchL: dco_decode_f_32(arr[4]),
      oklchC: dco_decode_f_32(arr[5]),
      oklchHDeg: dco_decode_f_32(arr[6]),
      suggestedTemperatureK: dco_decode_f_32(arr[7]),
      suggestedTint: dco_decode_f_32(arr[8]),
    );
  }

  @protected
  SensorExposureCapabilities dco_decode_sensor_exposure_capabilities(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 4)
      throw Exception('unexpected arr length: expect 4 but see ${arr.length}');
    return SensorExposureCapabilities(
      minShutterS: dco_decode_f_64(arr[0]),
      maxShutterS: dco_decode_f_64(arr[1]),
      minIso: dco_decode_u_32(arr[2]),
      maxIso: dco_decode_u_32(arr[3]),
    );
  }

  @protected
  SensorLogMode dco_decode_sensor_log_mode(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return SensorLogMode.values[raw as int];
  }

  @protected
  SensorRegion dco_decode_sensor_region(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 8)
      throw Exception('unexpected arr length: expect 8 but see ${arr.length}');
    return SensorRegion(
      left: dco_decode_u_32(arr[0]),
      top: dco_decode_u_32(arr[1]),
      right: dco_decode_u_32(arr[2]),
      bottom: dco_decode_u_32(arr[3]),
      centerX: dco_decode_u_32(arr[4]),
      centerY: dco_decode_u_32(arr[5]),
      normX: dco_decode_f_32(arr[6]),
      normY: dco_decode_f_32(arr[7]),
    );
  }

  @protected
  SolarizationMode dco_decode_solarization_mode(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return SolarizationMode.values[raw as int];
  }

  @protected
  SpectralCustomFilter dco_decode_spectral_custom_filter(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 8)
      throw Exception('unexpected arr length: expect 8 but see ${arr.length}');
    return SpectralCustomFilter(
      shape: dco_decode_spectral_filter_shape(arr[0]),
      loNm: dco_decode_f_32(arr[1]),
      hiNm: dco_decode_f_32(arr[2]),
      loRollNm: dco_decode_f_32(arr[3]),
      hiRollNm: dco_decode_f_32(arr[4]),
      floor: dco_decode_f_32(arr[5]),
      strength: dco_decode_f_32(arr[6]),
      compensateExposure: dco_decode_bool(arr[7]),
    );
  }

  @protected
  SpectralEmulsionMode dco_decode_spectral_emulsion_mode(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return SpectralEmulsionMode.values[raw as int];
  }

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
}
