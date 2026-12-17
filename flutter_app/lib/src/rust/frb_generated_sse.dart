// GENERATED PART FILE - DO NOT EDIT
// ignore_for_file: unused_import, unused_element, unnecessary_import, duplicate_ignore, invalid_use_of_internal_member, annotate_overrides, non_constant_identifier_names, curly_braces_in_flow_control_structures, prefer_const_literals_to_create_immutables, unused_field

part of 'frb_generated.dart';

abstract class RustLibApiImplSse extends RustLibApiImplDco4
    implements RustLibApi {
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
  AfSubjectLockRequest sse_decode_af_subject_lock_request(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_width = sse_decode_u_32(deserializer);
    var var_height = sse_decode_u_32(deserializer);
    var var_mode = sse_decode_af_tracking_mode(deserializer);
    var var_centerXNorm = sse_decode_f_32(deserializer);
    var var_centerYNorm = sse_decode_f_32(deserializer);
    var var_widthNorm = sse_decode_f_32(deserializer);
    var var_heightNorm = sse_decode_f_32(deserializer);
    return AfSubjectLockRequest(
        width: var_width,
        height: var_height,
        mode: var_mode,
        centerXNorm: var_centerXNorm,
        centerYNorm: var_centerYNorm,
        widthNorm: var_widthNorm,
        heightNorm: var_heightNorm);
  }

  @protected
  AfTrackingMode sse_decode_af_tracking_mode(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return AfTrackingMode.values[inner];
  }

  @protected
  AfTrackingRequest sse_decode_af_tracking_request(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_mode = sse_decode_af_tracking_mode(deserializer);
    var var_width = sse_decode_u_32(deserializer);
    var var_height = sse_decode_u_32(deserializer);
    var var_hardwareFaces = sse_decode_list_hardware_face_rect(deserializer);
    var var_hasAnchorPoint = sse_decode_bool(deserializer);
    var var_anchorXNorm = sse_decode_f_32(deserializer);
    var var_anchorYNorm = sse_decode_f_32(deserializer);
    var var_hasPreviousTrack = sse_decode_bool(deserializer);
    var var_prevCenterXNorm = sse_decode_f_32(deserializer);
    var var_prevCenterYNorm = sse_decode_f_32(deserializer);
    var var_prevWidthNorm = sse_decode_f_32(deserializer);
    var var_prevHeightNorm = sse_decode_f_32(deserializer);
    return AfTrackingRequest(
        mode: var_mode,
        width: var_width,
        height: var_height,
        hardwareFaces: var_hardwareFaces,
        hasAnchorPoint: var_hasAnchorPoint,
        anchorXNorm: var_anchorXNorm,
        anchorYNorm: var_anchorYNorm,
        hasPreviousTrack: var_hasPreviousTrack,
        prevCenterXNorm: var_prevCenterXNorm,
        prevCenterYNorm: var_prevCenterYNorm,
        prevWidthNorm: var_prevWidthNorm,
        prevHeightNorm: var_prevHeightNorm);
  }

  @protected
  AfTrackingUpdate sse_decode_af_tracking_update(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_mode = sse_decode_af_tracking_mode(deserializer);
    var var_subjectKind = sse_decode_tracked_subject_kind(deserializer);
    var var_trackingLocked = sse_decode_bool(deserializer);
    var var_centerXNorm = sse_decode_f_32(deserializer);
    var var_centerYNorm = sse_decode_f_32(deserializer);
    var var_widthNorm = sse_decode_f_32(deserializer);
    var var_heightNorm = sse_decode_f_32(deserializer);
    var var_confidence = sse_decode_f_32(deserializer);
    var var_estimatedDistanceM = sse_decode_f_32(deserializer);
    return AfTrackingUpdate(
        mode: var_mode,
        subjectKind: var_subjectKind,
        trackingLocked: var_trackingLocked,
        centerXNorm: var_centerXNorm,
        centerYNorm: var_centerYNorm,
        widthNorm: var_widthNorm,
        heightNorm: var_heightNorm,
        confidence: var_confidence,
        estimatedDistanceM: var_estimatedDistanceM);
  }

  @protected
  AnamorphicCoating sse_decode_anamorphic_coating(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return AnamorphicCoating.values[inner];
  }

  @protected
  AnamorphicDesqueeze sse_decode_anamorphic_desqueeze(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return AnamorphicDesqueeze.values[inner];
  }

  @protected
  ApertureBladeCount sse_decode_aperture_blade_count(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return ApertureBladeCount.values[inner];
  }

  @protected
  ArchivalDngOutcome sse_decode_archival_dng_outcome(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return ArchivalDngOutcome.values[inner];
  }

  @protected
  ArchivalDngReport sse_decode_archival_dng_report(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_outcome = sse_decode_archival_dng_outcome(deserializer);
    var var_originalBytes = sse_decode_u_64(deserializer);
    var var_archivedBytes = sse_decode_u_64(deserializer);
    return ArchivalDngReport(
        outcome: var_outcome,
        originalBytes: var_originalBytes,
        archivedBytes: var_archivedBytes);
  }

  @protected
  AspectFrame sse_decode_aspect_frame(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return AspectFrame.values[inner];
  }

  @protected
  AutoExposureLimits sse_decode_auto_exposure_limits(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_minIso = sse_decode_u_32(deserializer);
    var var_maxIso = sse_decode_u_32(deserializer);
    var var_minShutterSpeedS = sse_decode_f_64(deserializer);
    var var_maxShutterSpeedS = sse_decode_f_64(deserializer);
    var var_reciprocalFocalMinShutter = sse_decode_bool(deserializer);
    return AutoExposureLimits(
        minIso: var_minIso,
        maxIso: var_maxIso,
        minShutterSpeedS: var_minShutterSpeedS,
        maxShutterSpeedS: var_maxShutterSpeedS,
        reciprocalFocalMinShutter: var_reciprocalFocalMinShutter);
  }

  @protected
  AutoExposureReadoutInput sse_decode_auto_exposure_readout_input(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_rawIso = sse_decode_u_32(deserializer);
    var var_rawShutterS = sse_decode_f_64(deserializer);
    var var_prevDisplayIso = sse_decode_u_32(deserializer);
    var var_prevDisplayShutterS = sse_decode_f_64(deserializer);
    var var_elapsedSinceIsoChangeMs = sse_decode_u_32(deserializer);
    var var_elapsedSinceShutterChangeMs = sse_decode_u_32(deserializer);
    var var_limits = sse_decode_auto_exposure_limits(deserializer);
    var var_focalLengthMm = sse_decode_f_32(deserializer);
    return AutoExposureReadoutInput(
        rawIso: var_rawIso,
        rawShutterS: var_rawShutterS,
        prevDisplayIso: var_prevDisplayIso,
        prevDisplayShutterS: var_prevDisplayShutterS,
        elapsedSinceIsoChangeMs: var_elapsedSinceIsoChangeMs,
        elapsedSinceShutterChangeMs: var_elapsedSinceShutterChangeMs,
        limits: var_limits,
        focalLengthMm: var_focalLengthMm);
  }

  @protected
  AutoGeometrySuggestion sse_decode_auto_geometry_suggestion(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_horizonRollDeg = sse_decode_f_32(deserializer);
    var var_keystonePitch = sse_decode_f_32(deserializer);
    var var_confidence = sse_decode_f_32(deserializer);
    return AutoGeometrySuggestion(
        horizonRollDeg: var_horizonRollDeg,
        keystonePitch: var_keystonePitch,
        confidence: var_confidence);
  }

  @protected
  AutoSolveKind sse_decode_auto_solve_kind(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return AutoSolveKind.values[inner];
  }

  @protected
  AutoSolveResult sse_decode_auto_solve_result(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_kind = sse_decode_auto_solve_kind(deserializer);
    var var_temperatureK = sse_decode_f_32(deserializer);
    var var_tint = sse_decode_f_32(deserializer);
    var var_exposureCompensation = sse_decode_f_32(deserializer);
    var var_highlightRolloff = sse_decode_f_32(deserializer);
    var var_shadowLift = sse_decode_f_32(deserializer);
    var var_denoiseLuma = sse_decode_f_32(deserializer);
    var var_denoiseChroma = sse_decode_f_32(deserializer);
    var var_horizonRollDeg = sse_decode_f_32(deserializer);
    var var_keystonePitch = sse_decode_f_32(deserializer);
    var var_addedDustSpots = sse_decode_u_32(deserializer);
    var var_negativeScanConfig =
        sse_decode_opt_box_autoadd_negative_scan_config(deserializer);
    var var_confidence = sse_decode_f_32(deserializer);
    var var_sampledFrameCount = sse_decode_u_32(deserializer);
    var var_summary = sse_decode_String(deserializer);
    return AutoSolveResult(
        kind: var_kind,
        temperatureK: var_temperatureK,
        tint: var_tint,
        exposureCompensation: var_exposureCompensation,
        highlightRolloff: var_highlightRolloff,
        shadowLift: var_shadowLift,
        denoiseLuma: var_denoiseLuma,
        denoiseChroma: var_denoiseChroma,
        horizonRollDeg: var_horizonRollDeg,
        keystonePitch: var_keystonePitch,
        addedDustSpots: var_addedDustSpots,
        negativeScanConfig: var_negativeScanConfig,
        confidence: var_confidence,
        sampledFrameCount: var_sampledFrameCount,
        summary: var_summary);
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
  BayerRawDevelopInput sse_decode_bayer_raw_develop_input(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_rawBytes = sse_decode_list_prim_u_8_strict(deserializer);
    var var_width = sse_decode_u_32(deserializer);
    var var_height = sse_decode_u_32(deserializer);
    var var_recipe = sse_decode_film_recipe(deserializer);
    var var_stockId = sse_decode_opt_box_autoadd_film_stock_id(deserializer);
    var var_format = sse_decode_photo_delivery_format(deserializer);
    var var_quality = sse_decode_u_8(deserializer);
    var var_includeDng = sse_decode_bool(deserializer);
    return BayerRawDevelopInput(
        rawBytes: var_rawBytes,
        width: var_width,
        height: var_height,
        recipe: var_recipe,
        stockId: var_stockId,
        format: var_format,
        quality: var_quality,
        includeDng: var_includeDng);
  }

  @protected
  BleachBypassMode sse_decode_bleach_bypass_mode(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return BleachBypassMode.values[inner];
  }

  @protected
  bool sse_decode_bool(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return deserializer.buffer.getUint8() != 0;
  }

  @protected
  BoundedExposureResult sse_decode_bounded_exposure_result(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_shutterSpeedS = sse_decode_f_64(deserializer);
    var var_exposureTimeNs = sse_decode_u_64(deserializer);
    var var_iso = sse_decode_u_32(deserializer);
    var var_clampedIso = sse_decode_bool(deserializer);
    var var_clampedShutter = sse_decode_bool(deserializer);
    var var_residualEvOffset = sse_decode_f_32(deserializer);
    return BoundedExposureResult(
        shutterSpeedS: var_shutterSpeedS,
        exposureTimeNs: var_exposureTimeNs,
        iso: var_iso,
        clampedIso: var_clampedIso,
        clampedShutter: var_clampedShutter,
        residualEvOffset: var_residualEvOffset);
  }

  @protected
  AfSubjectLockRequest sse_decode_box_autoadd_af_subject_lock_request(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_af_subject_lock_request(deserializer));
  }

  @protected
  AfTrackingRequest sse_decode_box_autoadd_af_tracking_request(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_af_tracking_request(deserializer));
  }

  @protected
  ArchivalDngReport sse_decode_box_autoadd_archival_dng_report(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_archival_dng_report(deserializer));
  }

  @protected
  AutoExposureLimits sse_decode_box_autoadd_auto_exposure_limits(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_auto_exposure_limits(deserializer));
  }

  @protected
  AutoExposureReadoutInput sse_decode_box_autoadd_auto_exposure_readout_input(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_auto_exposure_readout_input(deserializer));
  }

  @protected
  BayerRawDevelopInput sse_decode_box_autoadd_bayer_raw_develop_input(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_bayer_raw_develop_input(deserializer));
  }

  @protected
  CaptureDeliveryOptions sse_decode_box_autoadd_capture_delivery_options(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_capture_delivery_options(deserializer));
  }

  @protected
  CaptureFinishing sse_decode_box_autoadd_capture_finishing(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_capture_finishing(deserializer));
  }

  @protected
  CaptureTimestamp sse_decode_box_autoadd_capture_timestamp(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_capture_timestamp(deserializer));
  }

  @protected
  CloseFocusHandoffRequest sse_decode_box_autoadd_close_focus_handoff_request(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_close_focus_handoff_request(deserializer));
  }

  @protected
  CloseFocusHandoffResult sse_decode_box_autoadd_close_focus_handoff_result(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_close_focus_handoff_result(deserializer));
  }

  @protected
  ColorCurvesConfig sse_decode_box_autoadd_color_curves_config(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_color_curves_config(deserializer));
  }

  @protected
  CompositeFramesRequest sse_decode_box_autoadd_composite_frames_request(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_composite_frames_request(deserializer));
  }

  @protected
  DevelopedFrameManifest sse_decode_box_autoadd_developed_frame_manifest(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_developed_frame_manifest(deserializer));
  }

  @protected
  double sse_decode_box_autoadd_f_32(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_f_32(deserializer));
  }

  @protected
  double sse_decode_box_autoadd_f_64(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_f_64(deserializer));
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
  FrbInteractiveLodMode sse_decode_box_autoadd_frb_interactive_lod_mode(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_frb_interactive_lod_mode(deserializer));
  }

  @protected
  FrbLutExportQaSummary sse_decode_box_autoadd_frb_lut_export_qa_summary(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_frb_lut_export_qa_summary(deserializer));
  }

  @protected
  FrbLutExportRequest sse_decode_box_autoadd_frb_lut_export_request(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_frb_lut_export_request(deserializer));
  }

  @protected
  FrbPhotoEditDocument sse_decode_box_autoadd_frb_photo_edit_document(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_frb_photo_edit_document(deserializer));
  }

  @protected
  FrbRecipeModifier sse_decode_box_autoadd_frb_recipe_modifier(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_frb_recipe_modifier(deserializer));
  }

  @protected
  FreeformSplineCurve sse_decode_box_autoadd_freeform_spline_curve(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_freeform_spline_curve(deserializer));
  }

  @protected
  GpsCoordinates sse_decode_box_autoadd_gps_coordinates(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_gps_coordinates(deserializer));
  }

  @protected
  GraduatedNdRecipe sse_decode_box_autoadd_graduated_nd_recipe(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_graduated_nd_recipe(deserializer));
  }

  @protected
  GravityVector sse_decode_box_autoadd_gravity_vector(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_gravity_vector(deserializer));
  }

  @protected
  HorizonLevelState sse_decode_box_autoadd_horizon_level_state(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_horizon_level_state(deserializer));
  }

  @protected
  ImuOrientationState sse_decode_box_autoadd_imu_orientation_state(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_imu_orientation_state(deserializer));
  }

  @protected
  ImuSampleInput sse_decode_box_autoadd_imu_sample_input(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_imu_sample_input(deserializer));
  }

  @protected
  LensRoute sse_decode_box_autoadd_lens_route(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_lens_route(deserializer));
  }

  @protected
  LocalLaplacianConfig sse_decode_box_autoadd_local_laplacian_config(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_local_laplacian_config(deserializer));
  }

  @protected
  MeteredExposureInput sse_decode_box_autoadd_metered_exposure_input(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_metered_exposure_input(deserializer));
  }

  @protected
  NegativeScanConfig sse_decode_box_autoadd_negative_scan_config(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_negative_scan_config(deserializer));
  }

  @protected
  PhotoFrameSpec sse_decode_box_autoadd_photo_frame_spec(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_photo_frame_spec(deserializer));
  }

  @protected
  PreviewExposureMatch sse_decode_box_autoadd_preview_exposure_match(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_preview_exposure_match(deserializer));
  }

  @protected
  QrScanDetection sse_decode_box_autoadd_qr_scan_detection(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_qr_scan_detection(deserializer));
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
  SpectralCustomFilter sse_decode_box_autoadd_spectral_custom_filter(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_spectral_custom_filter(deserializer));
  }

  @protected
  SpectralEnlargerConfig sse_decode_box_autoadd_spectral_enlarger_config(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_spectral_enlarger_config(deserializer));
  }

  @protected
  int sse_decode_box_autoadd_u_32(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_u_32(deserializer));
  }

  @protected
  BigInt sse_decode_box_autoadd_u_64(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_u_64(deserializer));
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
  WebAutoExposureInput sse_decode_box_autoadd_web_auto_exposure_input(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    return (sse_decode_web_auto_exposure_input(deserializer));
  }

  @protected
  CameraLensRoutingCandidate sse_decode_camera_lens_routing_candidate(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_cameraId = sse_decode_String(deserializer);
    var var_equivalentFocalMm = sse_decode_f_64(deserializer);
    var var_effectiveMegapixels = sse_decode_f_64(deserializer);
    var var_minFocusDistanceDiopters =
        sse_decode_opt_box_autoadd_f_64(deserializer);
    return CameraLensRoutingCandidate(
        cameraId: var_cameraId,
        equivalentFocalMm: var_equivalentFocalMm,
        effectiveMegapixels: var_effectiveMegapixels,
        minFocusDistanceDiopters: var_minFocusDistanceDiopters);
  }

  @protected
  CaptureDeliveryOptions sse_decode_capture_delivery_options(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_format = sse_decode_photo_delivery_format(deserializer);
    var var_quality = sse_decode_u_8(deserializer);
    var var_captureTimestamp =
        sse_decode_opt_box_autoadd_capture_timestamp(deserializer);
    return CaptureDeliveryOptions(
        format: var_format,
        quality: var_quality,
        captureTimestamp: var_captureTimestamp);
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
    var var_gps = sse_decode_opt_box_autoadd_gps_coordinates(deserializer);
    var var_previewExposureMatch =
        sse_decode_opt_box_autoadd_preview_exposure_match(deserializer);
    return CaptureFinishing(
        framing: var_framing,
        orientation: var_orientation,
        output: var_output,
        gps: var_gps,
        previewExposureMatch: var_previewExposureMatch);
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
  CaptureTimestamp sse_decode_capture_timestamp(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_unixEpochMs = sse_decode_i_64(deserializer);
    var var_utcOffsetMinutes = sse_decode_i_16(deserializer);
    return CaptureTimestamp(
        unixEpochMs: var_unixEpochMs, utcOffsetMinutes: var_utcOffsetMinutes);
  }

  @protected
  ChannelIsolationMode sse_decode_channel_isolation_mode(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return ChannelIsolationMode.values[inner];
  }

  @protected
  CloseFocusHandoffRequest sse_decode_close_focus_handoff_request(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_isRearCamera = sse_decode_bool(deserializer);
    var var_sourceCameraId = sse_decode_String(deserializer);
    var var_defaultMainCameraId = sse_decode_opt_String(deserializer);
    var var_framedFocalMmOverride =
        sse_decode_opt_box_autoadd_f_64(deserializer);
    var var_candidates =
        sse_decode_list_camera_lens_routing_candidate(deserializer);
    var var_focusDistanceM = sse_decode_opt_box_autoadd_f_64(deserializer);
    var var_sensorDiopters = sse_decode_opt_box_autoadd_f_64(deserializer);
    return CloseFocusHandoffRequest(
        isRearCamera: var_isRearCamera,
        sourceCameraId: var_sourceCameraId,
        defaultMainCameraId: var_defaultMainCameraId,
        framedFocalMmOverride: var_framedFocalMmOverride,
        candidates: var_candidates,
        focusDistanceM: var_focusDistanceM,
        sensorDiopters: var_sensorDiopters);
  }

  @protected
  CloseFocusHandoffResult sse_decode_close_focus_handoff_result(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_targetCameraId = sse_decode_String(deserializer);
    var var_targetEquivalentFocalMm = sse_decode_f_64(deserializer);
    var var_cropFactor = sse_decode_f_64(deserializer);
    var var_exitDistanceM = sse_decode_f_64(deserializer);
    var var_isTeleCloseFocus = sse_decode_bool(deserializer);
    var var_minTriggerDiopters = sse_decode_opt_box_autoadd_f_64(deserializer);
    var var_shouldEnter = sse_decode_bool(deserializer);
    var var_shouldExit = sse_decode_bool(deserializer);
    return CloseFocusHandoffResult(
        targetCameraId: var_targetCameraId,
        targetEquivalentFocalMm: var_targetEquivalentFocalMm,
        cropFactor: var_cropFactor,
        exitDistanceM: var_exitDistanceM,
        isTeleCloseFocus: var_isTeleCloseFocus,
        minTriggerDiopters: var_minTriggerDiopters,
        shouldEnter: var_shouldEnter,
        shouldExit: var_shouldExit);
  }

  @protected
  ColorBalanceThreeWay sse_decode_color_balance_three_way(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_shadowLuma = sse_decode_f_32(deserializer);
    var var_midtoneHueDeg = sse_decode_f_32(deserializer);
    var var_midtoneSaturation = sse_decode_f_32(deserializer);
    var var_midtoneLuma = sse_decode_f_32(deserializer);
    var var_highlightLuma = sse_decode_f_32(deserializer);
    return ColorBalanceThreeWay(
        shadowLuma: var_shadowLuma,
        midtoneHueDeg: var_midtoneHueDeg,
        midtoneSaturation: var_midtoneSaturation,
        midtoneLuma: var_midtoneLuma,
        highlightLuma: var_highlightLuma);
  }

  @protected
  ColorCurvesConfig sse_decode_color_curves_config(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_masterLuma =
        sse_decode_opt_box_autoadd_freeform_spline_curve(deserializer);
    var var_red =
        sse_decode_opt_box_autoadd_freeform_spline_curve(deserializer);
    var var_green =
        sse_decode_opt_box_autoadd_freeform_spline_curve(deserializer);
    var var_blue =
        sse_decode_opt_box_autoadd_freeform_spline_curve(deserializer);
    var var_chromaByLuma = sse_decode_opt_f_32_array_8(deserializer);
    var var_chromaByChroma = sse_decode_opt_f_32_array_8(deserializer);
    var var_guidedOklabChromaSmooth = sse_decode_f_32(deserializer);
    return ColorCurvesConfig(
        masterLuma: var_masterLuma,
        red: var_red,
        green: var_green,
        blue: var_blue,
        chromaByLuma: var_chromaByLuma,
        chromaByChroma: var_chromaByChroma,
        guidedOklabChromaSmooth: var_guidedOklabChromaSmooth);
  }

  @protected
  CompositeFramesRequest sse_decode_composite_frames_request(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_frames = sse_decode_list_list_prim_u_8_strict(deserializer);
    var var_blendMode = sse_decode_multi_exposure_blend_mode(deserializer);
    var var_autoEv = sse_decode_bool(deserializer);
    var var_recipe = sse_decode_film_recipe(deserializer);
    var var_stockId = sse_decode_opt_box_autoadd_film_stock_id(deserializer);
    var var_format = sse_decode_photo_delivery_format(deserializer);
    var var_quality = sse_decode_u_8(deserializer);
    return CompositeFramesRequest(
        frames: var_frames,
        blendMode: var_blendMode,
        autoEv: var_autoEv,
        recipe: var_recipe,
        stockId: var_stockId,
        format: var_format,
        quality: var_quality);
  }

  @protected
  CrossProcessMode sse_decode_cross_process_mode(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return CrossProcessMode.values[inner];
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
  DarkroomToner sse_decode_darkroom_toner(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return DarkroomToner.values[inner];
  }

  @protected
  DecodedRgbBmpFrame sse_decode_decoded_rgb_bmp_frame(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_rgbBytes = sse_decode_list_prim_u_8_strict(deserializer);
    var var_width = sse_decode_u_32(deserializer);
    var var_height = sse_decode_u_32(deserializer);
    return DecodedRgbBmpFrame(
        rgbBytes: var_rgbBytes, width: var_width, height: var_height);
  }

  @protected
  DehazeMode sse_decode_dehaze_mode(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return DehazeMode.values[inner];
  }

  @protected
  DeliveredCaptureFile sse_decode_delivered_capture_file(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_developed = sse_decode_developed_capture_file(deserializer);
    var var_deliveryFormat = sse_decode_photo_delivery_format(deserializer);
    var var_captureTimestamp =
        sse_decode_opt_box_autoadd_capture_timestamp(deserializer);
    var var_sourceDngArchival =
        sse_decode_opt_box_autoadd_archival_dng_report(deserializer);
    return DeliveredCaptureFile(
        developed: var_developed,
        deliveryFormat: var_deliveryFormat,
        captureTimestamp: var_captureTimestamp,
        sourceDngArchival: var_sourceDngArchival);
  }

  @protected
  DepthOfFieldZone sse_decode_depth_of_field_zone(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_nearLimitM = sse_decode_f_32(deserializer);
    var var_farLimitM = sse_decode_f_32(deserializer);
    var var_hyperfocalDistanceM = sse_decode_f_32(deserializer);
    return DepthOfFieldZone(
        nearLimitM: var_nearLimitM,
        farLimitM: var_farLimitM,
        hyperfocalDistanceM: var_hyperfocalDistanceM);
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
    var var_exposureMatchEv = sse_decode_f_32(deserializer);
    var var_contrastMatchDelta = sse_decode_f_32(deserializer);
    return DevelopedCaptureFile(
        outputJpegPath: var_outputJpegPath,
        outputDngPath: var_outputDngPath,
        previewJpegBytes: var_previewJpegBytes,
        ungradedPreviewJpegBytes: var_ungradedPreviewJpegBytes,
        tier: var_tier,
        plan: var_plan,
        manifest: var_manifest,
        exposureMatchEv: var_exposureMatchEv,
        contrastMatchDelta: var_contrastMatchDelta);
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
    var var_gps = sse_decode_opt_box_autoadd_gps_coordinates(deserializer);
    var var_stackId = sse_decode_opt_String(deserializer);
    var var_rawOwnerId = sse_decode_opt_String(deserializer);
    var var_renderOrdinal = sse_decode_u_32(deserializer);
    var var_isRawOnly = sse_decode_bool(deserializer);
    return DevelopedFrameManifest(
        formatVersion: var_formatVersion,
        width: var_width,
        height: var_height,
        executionBackend: var_executionBackend,
        processingTimeMs: var_processingTimeMs,
        scopes: var_scopes,
        rawMetadata: var_rawMetadata,
        gps: var_gps,
        stackId: var_stackId,
        rawOwnerId: var_rawOwnerId,
        renderOrdinal: var_renderOrdinal,
        isRawOnly: var_isRawOnly);
  }
}
