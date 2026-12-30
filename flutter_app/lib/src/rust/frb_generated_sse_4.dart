// GENERATED PART FILE - DO NOT EDIT
// ignore_for_file: unused_import, unused_element, unnecessary_import, duplicate_ignore, invalid_use_of_internal_member, annotate_overrides, non_constant_identifier_names, curly_braces_in_flow_control_structures, prefer_const_literals_to_create_immutables, unused_field

part of 'frb_generated.dart';

abstract class RustLibApiImplSse4 extends RustLibApiImplSse3
    implements RustLibApi {
  RustLibApiImplSse4({
    required super.handler,
    required super.wire,
    required super.generalizedFrbRustBinding,
    required super.portManager,
  });

  @protected
  LiveViewfinderFrameRequest sse_decode_live_viewfinder_frame_request(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_scene = sse_decode_synthetic_scene_preset(deserializer);
    var var_width = sse_decode_u_32(deserializer);
    var var_height = sse_decode_u_32(deserializer);
    var var_recipe = sse_decode_film_recipe(deserializer);
    var var_stockId = sse_decode_opt_box_autoadd_film_stock_id(deserializer);
    var var_iso = sse_decode_u_32(deserializer);
    var var_shutterSpeedS = sse_decode_f_32(deserializer);
    var var_focusDistanceM = sse_decode_f_32(deserializer);
    var var_timeSec = sse_decode_f_32(deserializer);
    var var_useBayerRawPipeline = sse_decode_bool(deserializer);
    return LiveViewfinderFrameRequest(
      scene: var_scene,
      width: var_width,
      height: var_height,
      recipe: var_recipe,
      stockId: var_stockId,
      iso: var_iso,
      shutterSpeedS: var_shutterSpeedS,
      focusDistanceM: var_focusDistanceM,
      timeSec: var_timeSec,
      useBayerRawPipeline: var_useBayerRawPipeline,
    );
  }

  @protected
  LocalAdjustmentLayer sse_decode_local_adjustment_layer(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_enabled = sse_decode_bool(deserializer);
    var var_kind = sse_decode_local_mask_kind(deserializer);
    var var_opacity = sse_decode_f_32(deserializer);
    var var_invert = sse_decode_bool(deserializer);
    var var_showMaskOverlay = sse_decode_bool(deserializer);
    var var_feather = sse_decode_f_32(deserializer);
    var var_selectivity = sse_decode_f_32(deserializer);
    var var_startX = sse_decode_f_32(deserializer);
    var var_startY = sse_decode_f_32(deserializer);
    var var_endX = sse_decode_f_32(deserializer);
    var var_endY = sse_decode_f_32(deserializer);
    var var_centerX = sse_decode_f_32(deserializer);
    var var_centerY = sse_decode_f_32(deserializer);
    var var_radiusX = sse_decode_f_32(deserializer);
    var var_radiusY = sse_decode_f_32(deserializer);
    var var_lumaMin = sse_decode_f_32(deserializer);
    var var_lumaMax = sse_decode_f_32(deserializer);
    var var_seeds = sse_decode_list_magic_mask_seed(deserializer);
    var var_exposureEv = sse_decode_f_32(deserializer);
    var var_contrast = sse_decode_f_32(deserializer);
    var var_highlights = sse_decode_f_32(deserializer);
    var var_shadows = sse_decode_f_32(deserializer);
    var var_tempShift = sse_decode_f_32(deserializer);
    var var_tintShift = sse_decode_f_32(deserializer);
    var var_saturation = sse_decode_f_32(deserializer);
    var var_clarity = sse_decode_f_32(deserializer);
    var var_dehaze = sse_decode_f_32(deserializer);
    return LocalAdjustmentLayer(
      enabled: var_enabled,
      kind: var_kind,
      opacity: var_opacity,
      invert: var_invert,
      showMaskOverlay: var_showMaskOverlay,
      feather: var_feather,
      selectivity: var_selectivity,
      startX: var_startX,
      startY: var_startY,
      endX: var_endX,
      endY: var_endY,
      centerX: var_centerX,
      centerY: var_centerY,
      radiusX: var_radiusX,
      radiusY: var_radiusY,
      lumaMin: var_lumaMin,
      lumaMax: var_lumaMax,
      seeds: var_seeds,
      exposureEv: var_exposureEv,
      contrast: var_contrast,
      highlights: var_highlights,
      shadows: var_shadows,
      tempShift: var_tempShift,
      tintShift: var_tintShift,
      saturation: var_saturation,
      clarity: var_clarity,
      dehaze: var_dehaze,
    );
  }

  @protected
  LocalContrastMode sse_decode_local_contrast_mode(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return LocalContrastMode.values[inner];
  }

  @protected
  LocalLaplacianConfig sse_decode_local_laplacian_config(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_detailFine = sse_decode_f_32(deserializer);
    var var_detailMedium = sse_decode_f_32(deserializer);
    var var_detailCoarse = sse_decode_f_32(deserializer);
    var var_edgeSigma = sse_decode_f_32(deserializer);
    var var_shadowLift = sse_decode_f_32(deserializer);
    var var_highlightPull = sse_decode_f_32(deserializer);
    return LocalLaplacianConfig(
      detailFine: var_detailFine,
      detailMedium: var_detailMedium,
      detailCoarse: var_detailCoarse,
      edgeSigma: var_edgeSigma,
      shadowLift: var_shadowLift,
      highlightPull: var_highlightPull,
    );
  }

  @protected
  LocalMaskKind sse_decode_local_mask_kind(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return LocalMaskKind.values[inner];
  }

  @protected
  LoupeRoiCropResult sse_decode_loupe_roi_crop_result(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_width = sse_decode_u_32(deserializer);
    var var_height = sse_decode_u_32(deserializer);
    var var_fullWidth = sse_decode_u_32(deserializer);
    var var_fullHeight = sse_decode_u_32(deserializer);
    var var_bmpBytes = sse_decode_list_prim_u_8_strict(deserializer);
    return LoupeRoiCropResult(
      width: var_width,
      height: var_height,
      fullWidth: var_fullWidth,
      fullHeight: var_fullHeight,
      bmpBytes: var_bmpBytes,
    );
  }

  @protected
  LutHeaderProfile sse_decode_lut_header_profile(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return LutHeaderProfile.values[inner];
  }

  @protected
  LutInputSpace sse_decode_lut_input_space(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return LutInputSpace.values[inner];
  }

  @protected
  MagicMaskSeed sse_decode_magic_mask_seed(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_x = sse_decode_f_32(deserializer);
    var var_y = sse_decode_f_32(deserializer);
    var var_isPositive = sse_decode_bool(deserializer);
    return MagicMaskSeed(x: var_x, y: var_y, isPositive: var_isPositive);
  }

  @protected
  ManifestCodecError sse_decode_manifest_codec_error(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_kind = sse_decode_manifest_codec_error_kind(deserializer);
    var var_detail = sse_decode_String(deserializer);
    return ManifestCodecError(kind: var_kind, detail: var_detail);
  }

  @protected
  ManifestCodecErrorKind sse_decode_manifest_codec_error_kind(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return ManifestCodecErrorKind.values[inner];
  }

  @protected
  MeteredExposureInput sse_decode_metered_exposure_input(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_shutterS = sse_decode_f_64(deserializer);
    var var_iso = sse_decode_u_32(deserializer);
    var var_focalLengthMm = sse_decode_f_32(deserializer);
    return MeteredExposureInput(
      shutterS: var_shutterS,
      iso: var_iso,
      focalLengthMm: var_focalLengthMm,
    );
  }

  @protected
  ModifierBlendMode sse_decode_modifier_blend_mode(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return ModifierBlendMode.values[inner];
  }

  @protected
  ModifierKind sse_decode_modifier_kind(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return ModifierKind.values[inner];
  }

  @protected
  ModifierMediaSupport sse_decode_modifier_media_support(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return ModifierMediaSupport.values[inner];
  }

  @protected
  ModifierStageScope sse_decode_modifier_stage_scope(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return ModifierStageScope.values[inner];
  }

  @protected
  MonitoringOverlays sse_decode_monitoring_overlays(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_zebraStripesEnabled = sse_decode_bool(deserializer);
    var var_falseColorEnabled = sse_decode_bool(deserializer);
    var var_waveformEnabled = sse_decode_bool(deserializer);
    return MonitoringOverlays(
      zebraStripesEnabled: var_zebraStripesEnabled,
      falseColorEnabled: var_falseColorEnabled,
      waveformEnabled: var_waveformEnabled,
    );
  }

  @protected
  MonoContrastFilter sse_decode_mono_contrast_filter(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return MonoContrastFilter.values[inner];
  }

  @protected
  MultiExposureBlendMode sse_decode_multi_exposure_blend_mode(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return MultiExposureBlendMode.values[inner];
  }

  @protected
  NegativeDevelopState sse_decode_negative_develop_state(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_iso = sse_decode_u_32(deserializer);
    var var_exposureTimeNs = sse_decode_u_64(deserializer);
    var var_blackLevel = sse_decode_f_32(deserializer);
    var var_dpcThreshold = sse_decode_f_32(deserializer);
    var var_gicThreshold = sse_decode_f_32(deserializer);
    var var_highlightReconstruct = sse_decode_highlight_reconstruct_config(
      deserializer,
    );
    var var_lensShadingR = sse_decode_f_32(deserializer);
    var var_lensShadingG = sse_decode_f_32(deserializer);
    var var_lensShadingB = sse_decode_f_32(deserializer);
    var var_facePriorityWeight = sse_decode_f_32(deserializer);
    var var_time = sse_decode_f_32(deserializer);
    var var_logMode = sse_decode_sensor_log_mode(deserializer);
    var var_isRaw = sse_decode_recipe_input_domain(deserializer);
    var var_colorSpace = sse_decode_output_color_space(deserializer);
    var var_negativeScanInversion = sse_decode_bool(deserializer);
    var var_negativeScanConfig =
        sse_decode_opt_box_autoadd_negative_scan_config(deserializer);
    var var_smartAwb = sse_decode_bool(deserializer);
    var var_temperature = sse_decode_f_32(deserializer);
    var var_tint = sse_decode_f_32(deserializer);
    var var_smartExposure = sse_decode_bool(deserializer);
    var var_exposureCompensation = sse_decode_f_32(deserializer);
    var var_shadowLift = sse_decode_f_32(deserializer);
    var var_highlightRolloff = sse_decode_f_32(deserializer);
    var var_hdrIntensity = sse_decode_f_32(deserializer);
    var var_localTonemapStrength = sse_decode_f_32(deserializer);
    var var_denoiseLuma = sse_decode_f_32(deserializer);
    var var_denoiseChroma = sse_decode_f_32(deserializer);
    var var_sharpening = sse_decode_f_32(deserializer);
    var var_captureSharpening = sse_decode_f_32(deserializer);
    var var_defringeAmount = sse_decode_f_32(deserializer);
    var var_moireSuppression = sse_decode_f_32(deserializer);
    var var_chromaticAberrationAmount = sse_decode_f_32(deserializer);
    var var_lensDistortionAmount = sse_decode_f_32(deserializer);
    var var_lensDistortionK2 = sse_decode_f_32(deserializer);
    var var_lensCorrection = sse_decode_lens_correction_mode(deserializer);
    var var_framingMask = sse_decode_framing_aspect_ratio(deserializer);
    var var_framingMaskMode = sse_decode_framing_mask_opacity(deserializer);
    var var_desqueezeRatio = sse_decode_anamorphic_desqueeze(deserializer);
    var var_horizonRollDeg = sse_decode_f_32(deserializer);
    var var_keystonePitch = sse_decode_f_32(deserializer);
    var var_keystoneYaw = sse_decode_f_32(deserializer);
    var var_peakingSensitivity = sse_decode_f_32(deserializer);
    var var_peakingColor = sse_decode_focus_peaking_color(deserializer);
    var var_overlays = sse_decode_monitoring_overlays(deserializer);
    var var_spotHeals = sse_decode_list_spot_heal_stroke(deserializer);
    var var_localLayers = sse_decode_list_local_adjustment_layer(deserializer);
    var var_colorSlices = sse_decode_list_targeted_color_slice(deserializer);
    return NegativeDevelopState(
      iso: var_iso,
      exposureTimeNs: var_exposureTimeNs,
      blackLevel: var_blackLevel,
      dpcThreshold: var_dpcThreshold,
      gicThreshold: var_gicThreshold,
      highlightReconstruct: var_highlightReconstruct,
      lensShadingR: var_lensShadingR,
      lensShadingG: var_lensShadingG,
      lensShadingB: var_lensShadingB,
      facePriorityWeight: var_facePriorityWeight,
      time: var_time,
      logMode: var_logMode,
      isRaw: var_isRaw,
      colorSpace: var_colorSpace,
      negativeScanInversion: var_negativeScanInversion,
      negativeScanConfig: var_negativeScanConfig,
      smartAwb: var_smartAwb,
      temperature: var_temperature,
      tint: var_tint,
      smartExposure: var_smartExposure,
      exposureCompensation: var_exposureCompensation,
      shadowLift: var_shadowLift,
      highlightRolloff: var_highlightRolloff,
      hdrIntensity: var_hdrIntensity,
      localTonemapStrength: var_localTonemapStrength,
      denoiseLuma: var_denoiseLuma,
      denoiseChroma: var_denoiseChroma,
      sharpening: var_sharpening,
      captureSharpening: var_captureSharpening,
      defringeAmount: var_defringeAmount,
      moireSuppression: var_moireSuppression,
      chromaticAberrationAmount: var_chromaticAberrationAmount,
      lensDistortionAmount: var_lensDistortionAmount,
      lensDistortionK2: var_lensDistortionK2,
      lensCorrection: var_lensCorrection,
      framingMask: var_framingMask,
      framingMaskMode: var_framingMaskMode,
      desqueezeRatio: var_desqueezeRatio,
      horizonRollDeg: var_horizonRollDeg,
      keystonePitch: var_keystonePitch,
      keystoneYaw: var_keystoneYaw,
      peakingSensitivity: var_peakingSensitivity,
      peakingColor: var_peakingColor,
      overlays: var_overlays,
      spotHeals: var_spotHeals,
      localLayers: var_localLayers,
      colorSlices: var_colorSlices,
    );
  }

  @protected
  NegativeEmulsionProfile sse_decode_negative_emulsion_profile(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return NegativeEmulsionProfile.values[inner];
  }

  @protected
  NegativeScanConfig sse_decode_negative_scan_config(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_enabled = sse_decode_bool(deserializer);
    var var_dminRgb = sse_decode_f_32_array_3(deserializer);
    var var_densityOffset = sse_decode_f_32(deserializer);
    var var_dMax = sse_decode_f_32(deserializer);
    var var_paperGamma = sse_decode_f_32(deserializer);
    var var_printExposure = sse_decode_f_32(deserializer);
    var var_paperToe = sse_decode_f_32(deserializer);
    var var_paperShoulder = sse_decode_f_32(deserializer);
    return NegativeScanConfig(
      enabled: var_enabled,
      dminRgb: var_dminRgb,
      densityOffset: var_densityOffset,
      dMax: var_dMax,
      paperGamma: var_paperGamma,
      printExposure: var_printExposure,
      paperToe: var_paperToe,
      paperShoulder: var_paperShoulder,
    );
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
  ArchivalDngReport? sse_decode_opt_box_autoadd_archival_dng_report(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_archival_dng_report(deserializer));
    } else {
      return null;
    }
  }

  @protected
  CaptureTimestamp? sse_decode_opt_box_autoadd_capture_timestamp(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_capture_timestamp(deserializer));
    } else {
      return null;
    }
  }

  @protected
  CloseFocusHandoffResult?
  sse_decode_opt_box_autoadd_close_focus_handoff_result(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_close_focus_handoff_result(deserializer));
    } else {
      return null;
    }
  }

  @protected
  ColorCurvesConfig? sse_decode_opt_box_autoadd_color_curves_config(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_color_curves_config(deserializer));
    } else {
      return null;
    }
  }

  @protected
  double? sse_decode_opt_box_autoadd_f_32(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_f_32(deserializer));
    } else {
      return null;
    }
  }

  @protected
  double? sse_decode_opt_box_autoadd_f_64(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_f_64(deserializer));
    } else {
      return null;
    }
  }

  @protected
  FilmRecipe? sse_decode_opt_box_autoadd_film_recipe(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_film_recipe(deserializer));
    } else {
      return null;
    }
  }

  @protected
  FilmStockId? sse_decode_opt_box_autoadd_film_stock_id(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_film_stock_id(deserializer));
    } else {
      return null;
    }
  }

  @protected
  FrameScopes? sse_decode_opt_box_autoadd_frame_scopes(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_frame_scopes(deserializer));
    } else {
      return null;
    }
  }

  @protected
  FrbLutExportQaSummary? sse_decode_opt_box_autoadd_frb_lut_export_qa_summary(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_frb_lut_export_qa_summary(deserializer));
    } else {
      return null;
    }
  }

  @protected
  FreeformSplineCurve? sse_decode_opt_box_autoadd_freeform_spline_curve(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_freeform_spline_curve(deserializer));
    } else {
      return null;
    }
  }

  @protected
  GpsCoordinates? sse_decode_opt_box_autoadd_gps_coordinates(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_gps_coordinates(deserializer));
    } else {
      return null;
    }
  }

  @protected
  GraduatedNdRecipe? sse_decode_opt_box_autoadd_graduated_nd_recipe(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_graduated_nd_recipe(deserializer));
    } else {
      return null;
    }
  }

  @protected
  LensRoute? sse_decode_opt_box_autoadd_lens_route(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_lens_route(deserializer));
    } else {
      return null;
    }
  }

  @protected
  LocalLaplacianConfig? sse_decode_opt_box_autoadd_local_laplacian_config(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_local_laplacian_config(deserializer));
    } else {
      return null;
    }
  }

  @protected
  NegativeScanConfig? sse_decode_opt_box_autoadd_negative_scan_config(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_negative_scan_config(deserializer));
    } else {
      return null;
    }
  }

  @protected
  PreviewExposureMatch? sse_decode_opt_box_autoadd_preview_exposure_match(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_preview_exposure_match(deserializer));
    } else {
      return null;
    }
  }

  @protected
  QrScanDetection? sse_decode_opt_box_autoadd_qr_scan_detection(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_qr_scan_detection(deserializer));
    } else {
      return null;
    }
  }

  @protected
  RawMetadataInfo? sse_decode_opt_box_autoadd_raw_metadata_info(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_raw_metadata_info(deserializer));
    } else {
      return null;
    }
  }

  @protected
  SpectralCustomFilter? sse_decode_opt_box_autoadd_spectral_custom_filter(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_spectral_custom_filter(deserializer));
    } else {
      return null;
    }
  }

  @protected
  SpectralEnlargerConfig? sse_decode_opt_box_autoadd_spectral_enlarger_config(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_spectral_enlarger_config(deserializer));
    } else {
      return null;
    }
  }

  @protected
  int? sse_decode_opt_box_autoadd_u_32(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_u_32(deserializer));
    } else {
      return null;
    }
  }

  @protected
  BigInt? sse_decode_opt_box_autoadd_u_64(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_u_64(deserializer));
    } else {
      return null;
    }
  }

  @protected
  F32Array8? sse_decode_opt_f_32_array_8(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_f_32_array_8(deserializer));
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
  OpticalMistProfile sse_decode_optical_mist_profile(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return OpticalMistProfile.values[inner];
  }

  @protected
  OutputColorSpace sse_decode_output_color_space(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return OutputColorSpace.values[inner];
  }

  @protected
  OutputResolution sse_decode_output_resolution(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return OutputResolution.values[inner];
  }

  @protected
  ParsedPhotoExifInfo sse_decode_parsed_photo_exif_info(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_make = sse_decode_opt_String(deserializer);
    var var_model = sse_decode_opt_String(deserializer);
    var var_lensModel = sse_decode_opt_String(deserializer);
    var var_apertureFNumber = sse_decode_opt_box_autoadd_f_64(deserializer);
    var var_iso = sse_decode_opt_box_autoadd_u_32(deserializer);
    var var_shutterSpeedS = sse_decode_opt_box_autoadd_f_64(deserializer);
    var var_focalLengthMm = sse_decode_opt_box_autoadd_f_64(deserializer);
    var var_focalLength35MmEquiv = sse_decode_opt_box_autoadd_f_64(
      deserializer,
    );
    var var_effectiveFocalLengthMm = sse_decode_opt_box_autoadd_f_64(
      deserializer,
    );
    var var_captureTimestamp = sse_decode_opt_box_autoadd_capture_timestamp(
      deserializer,
    );
    var var_gps = sse_decode_opt_box_autoadd_gps_coordinates(deserializer);
    return ParsedPhotoExifInfo(
      make: var_make,
      model: var_model,
      lensModel: var_lensModel,
      apertureFNumber: var_apertureFNumber,
      iso: var_iso,
      shutterSpeedS: var_shutterSpeedS,
      focalLengthMm: var_focalLengthMm,
      focalLength35MmEquiv: var_focalLength35MmEquiv,
      effectiveFocalLengthMm: var_effectiveFocalLengthMm,
      captureTimestamp: var_captureTimestamp,
      gps: var_gps,
    );
  }

  @protected
  PhotoAutoSolveOutcome sse_decode_photo_auto_solve_outcome(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_document = sse_decode_frb_photo_edit_document(deserializer);
    var var_compiledRecipe = sse_decode_film_recipe(deserializer);
    var var_result = sse_decode_auto_solve_result(deserializer);
    return PhotoAutoSolveOutcome(
      document: var_document,
      compiledRecipe: var_compiledRecipe,
      result: var_result,
    );
  }

  @protected
  PhotoDeliveryFormat sse_decode_photo_delivery_format(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return PhotoDeliveryFormat.values[inner];
  }

  @protected
  PhotoFrameSpec sse_decode_photo_frame_spec(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_style = sse_decode_photo_frame_style(deserializer);
    var var_filmSimulation = sse_decode_String(deserializer);
    var var_stockCode = sse_decode_String(deserializer);
    var var_focalLengthMm = sse_decode_f_32(deserializer);
    var var_apertureFNumber = sse_decode_f_32(deserializer);
    var var_shutterSpeedS = sse_decode_f_64(deserializer);
    var var_iso = sse_decode_u_32(deserializer);
    var var_captionLabel = sse_decode_String(deserializer);
    var var_showFilmSimulation = sse_decode_bool(deserializer);
    var var_showExposureMetadata = sse_decode_bool(deserializer);
    var var_showCaptionLabel = sse_decode_bool(deserializer);
    return PhotoFrameSpec(
      style: var_style,
      filmSimulation: var_filmSimulation,
      stockCode: var_stockCode,
      focalLengthMm: var_focalLengthMm,
      apertureFNumber: var_apertureFNumber,
      shutterSpeedS: var_shutterSpeedS,
      iso: var_iso,
      captionLabel: var_captionLabel,
      showFilmSimulation: var_showFilmSimulation,
      showExposureMetadata: var_showExposureMetadata,
      showCaptionLabel: var_showCaptionLabel,
    );
  }

  @protected
  PhotoFrameStyle sse_decode_photo_frame_style(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return PhotoFrameStyle.values[inner];
  }

  @protected
  PhotoMetadataRestampRequest sse_decode_photo_metadata_restamp_request(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_make = sse_decode_String(deserializer);
    var var_model = sse_decode_String(deserializer);
    var var_lensModel = sse_decode_String(deserializer);
    var var_shutterSpeedS = sse_decode_f_64(deserializer);
    var var_iso = sse_decode_u_32(deserializer);
    var var_focalLengthMm = sse_decode_f_32(deserializer);
    var var_focalLength35MmEquiv = sse_decode_u_16(deserializer);
    var var_apertureFNumber = sse_decode_opt_box_autoadd_f_64(deserializer);
    var var_captureTimestamp = sse_decode_opt_box_autoadd_capture_timestamp(
      deserializer,
    );
    var var_gps = sse_decode_opt_box_autoadd_gps_coordinates(deserializer);
    var var_userCaption = sse_decode_opt_String(deserializer);
    var var_recipe = sse_decode_film_recipe(deserializer);
    var var_stockId = sse_decode_opt_box_autoadd_film_stock_id(deserializer);
    return PhotoMetadataRestampRequest(
      make: var_make,
      model: var_model,
      lensModel: var_lensModel,
      shutterSpeedS: var_shutterSpeedS,
      iso: var_iso,
      focalLengthMm: var_focalLengthMm,
      focalLength35MmEquiv: var_focalLength35MmEquiv,
      apertureFNumber: var_apertureFNumber,
      captureTimestamp: var_captureTimestamp,
      gps: var_gps,
      userCaption: var_userCaption,
      recipe: var_recipe,
      stockId: var_stockId,
    );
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
      pixelHeight: var_pixelHeight,
    );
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
  PreviewExposureMatch sse_decode_preview_exposure_match(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_targetMeanLumaIre = sse_decode_f_32(deserializer);
    var var_previewRecipeOffsetEv = sse_decode_f_32(deserializer);
    var var_targetLumaStdIre = sse_decode_opt_box_autoadd_f_32(deserializer);
    return PreviewExposureMatch(
      targetMeanLumaIre: var_targetMeanLumaIre,
      previewRecipeOffsetEv: var_previewRecipeOffsetEv,
      targetLumaStdIre: var_targetLumaStdIre,
    );
  }

  @protected
  PreviewFit sse_decode_preview_fit(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return PreviewFit.values[inner];
  }

  @protected
  PrintPaperProfile sse_decode_print_paper_profile(
    SseDeserializer deserializer,
  ) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return PrintPaperProfile.values[inner];
  }

  @protected
  PushPull sse_decode_push_pull(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return PushPull.values[inner];
  }

  @protected
  QrMatrix sse_decode_qr_matrix(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_width = sse_decode_u_32(deserializer);
    var var_modules = sse_decode_list_prim_u_8_strict(deserializer);
    return QrMatrix(width: var_width, modules: var_modules);
  }

  @protected
  QrPayloadKind sse_decode_qr_payload_kind(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return QrPayloadKind.values[inner];
  }
}
