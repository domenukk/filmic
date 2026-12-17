// GENERATED PART FILE - DO NOT EDIT
// ignore_for_file: unused_import, unused_element, unnecessary_import, duplicate_ignore, invalid_use_of_internal_member, annotate_overrides, non_constant_identifier_names, curly_braces_in_flow_control_structures, prefer_const_literals_to_create_immutables, unused_field

part of 'frb_generated.dart';

abstract class RustLibApiImplSseEncode extends RustLibApiImplSse5
    implements RustLibApi {
  RustLibApiImplSseEncode({
    required super.handler,
    required super.wire,
    required super.generalizedFrbRustBinding,
    required super.portManager,
  });

  @protected
  void sse_encode_String(String self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_list_prim_u_8_strict(utf8.encoder.convert(self), serializer);
  }

  @protected
  void sse_encode_af_subject_lock_request(
      AfSubjectLockRequest self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_32(self.width, serializer);
    sse_encode_u_32(self.height, serializer);
    sse_encode_af_tracking_mode(self.mode, serializer);
    sse_encode_f_32(self.centerXNorm, serializer);
    sse_encode_f_32(self.centerYNorm, serializer);
    sse_encode_f_32(self.widthNorm, serializer);
    sse_encode_f_32(self.heightNorm, serializer);
  }

  @protected
  void sse_encode_af_tracking_mode(
      AfTrackingMode self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_af_tracking_request(
      AfTrackingRequest self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_af_tracking_mode(self.mode, serializer);
    sse_encode_u_32(self.width, serializer);
    sse_encode_u_32(self.height, serializer);
    sse_encode_list_hardware_face_rect(self.hardwareFaces, serializer);
    sse_encode_bool(self.hasAnchorPoint, serializer);
    sse_encode_f_32(self.anchorXNorm, serializer);
    sse_encode_f_32(self.anchorYNorm, serializer);
    sse_encode_bool(self.hasPreviousTrack, serializer);
    sse_encode_f_32(self.prevCenterXNorm, serializer);
    sse_encode_f_32(self.prevCenterYNorm, serializer);
    sse_encode_f_32(self.prevWidthNorm, serializer);
    sse_encode_f_32(self.prevHeightNorm, serializer);
  }

  @protected
  void sse_encode_af_tracking_update(
      AfTrackingUpdate self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_af_tracking_mode(self.mode, serializer);
    sse_encode_tracked_subject_kind(self.subjectKind, serializer);
    sse_encode_bool(self.trackingLocked, serializer);
    sse_encode_f_32(self.centerXNorm, serializer);
    sse_encode_f_32(self.centerYNorm, serializer);
    sse_encode_f_32(self.widthNorm, serializer);
    sse_encode_f_32(self.heightNorm, serializer);
    sse_encode_f_32(self.confidence, serializer);
    sse_encode_f_32(self.estimatedDistanceM, serializer);
  }

  @protected
  void sse_encode_anamorphic_coating(
      AnamorphicCoating self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_anamorphic_desqueeze(
      AnamorphicDesqueeze self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_aperture_blade_count(
      ApertureBladeCount self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_archival_dng_outcome(
      ArchivalDngOutcome self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_archival_dng_report(
      ArchivalDngReport self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_archival_dng_outcome(self.outcome, serializer);
    sse_encode_u_64(self.originalBytes, serializer);
    sse_encode_u_64(self.archivedBytes, serializer);
  }

  @protected
  void sse_encode_aspect_frame(AspectFrame self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_auto_exposure_limits(
      AutoExposureLimits self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_32(self.minIso, serializer);
    sse_encode_u_32(self.maxIso, serializer);
    sse_encode_f_64(self.minShutterSpeedS, serializer);
    sse_encode_f_64(self.maxShutterSpeedS, serializer);
    sse_encode_bool(self.reciprocalFocalMinShutter, serializer);
  }

  @protected
  void sse_encode_auto_exposure_readout_input(
      AutoExposureReadoutInput self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_32(self.rawIso, serializer);
    sse_encode_f_64(self.rawShutterS, serializer);
    sse_encode_u_32(self.prevDisplayIso, serializer);
    sse_encode_f_64(self.prevDisplayShutterS, serializer);
    sse_encode_u_32(self.elapsedSinceIsoChangeMs, serializer);
    sse_encode_u_32(self.elapsedSinceShutterChangeMs, serializer);
    sse_encode_auto_exposure_limits(self.limits, serializer);
    sse_encode_f_32(self.focalLengthMm, serializer);
  }

  @protected
  void sse_encode_auto_geometry_suggestion(
      AutoGeometrySuggestion self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.horizonRollDeg, serializer);
    sse_encode_f_32(self.keystonePitch, serializer);
    sse_encode_f_32(self.confidence, serializer);
  }

  @protected
  void sse_encode_auto_solve_kind(
      AutoSolveKind self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_auto_solve_result(
      AutoSolveResult self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_auto_solve_kind(self.kind, serializer);
    sse_encode_f_32(self.temperatureK, serializer);
    sse_encode_f_32(self.tint, serializer);
    sse_encode_f_32(self.exposureCompensation, serializer);
    sse_encode_f_32(self.highlightRolloff, serializer);
    sse_encode_f_32(self.shadowLift, serializer);
    sse_encode_f_32(self.denoiseLuma, serializer);
    sse_encode_f_32(self.denoiseChroma, serializer);
    sse_encode_f_32(self.horizonRollDeg, serializer);
    sse_encode_f_32(self.keystonePitch, serializer);
    sse_encode_u_32(self.addedDustSpots, serializer);
    sse_encode_opt_box_autoadd_negative_scan_config(
        self.negativeScanConfig, serializer);
    sse_encode_f_32(self.confidence, serializer);
    sse_encode_u_32(self.sampledFrameCount, serializer);
    sse_encode_String(self.summary, serializer);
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
  void sse_encode_bayer_raw_develop_input(
      BayerRawDevelopInput self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_list_prim_u_8_strict(self.rawBytes, serializer);
    sse_encode_u_32(self.width, serializer);
    sse_encode_u_32(self.height, serializer);
    sse_encode_film_recipe(self.recipe, serializer);
    sse_encode_opt_box_autoadd_film_stock_id(self.stockId, serializer);
    sse_encode_photo_delivery_format(self.format, serializer);
    sse_encode_u_8(self.quality, serializer);
    sse_encode_bool(self.includeDng, serializer);
  }

  @protected
  void sse_encode_bleach_bypass_mode(
      BleachBypassMode self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_bool(bool self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    serializer.buffer.putUint8(self ? 1 : 0);
  }

  @protected
  void sse_encode_bounded_exposure_result(
      BoundedExposureResult self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_64(self.shutterSpeedS, serializer);
    sse_encode_u_64(self.exposureTimeNs, serializer);
    sse_encode_u_32(self.iso, serializer);
    sse_encode_bool(self.clampedIso, serializer);
    sse_encode_bool(self.clampedShutter, serializer);
    sse_encode_f_32(self.residualEvOffset, serializer);
  }

  @protected
  void sse_encode_box_autoadd_af_subject_lock_request(
      AfSubjectLockRequest self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_af_subject_lock_request(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_af_tracking_request(
      AfTrackingRequest self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_af_tracking_request(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_archival_dng_report(
      ArchivalDngReport self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_archival_dng_report(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_auto_exposure_limits(
      AutoExposureLimits self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_auto_exposure_limits(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_auto_exposure_readout_input(
      AutoExposureReadoutInput self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_auto_exposure_readout_input(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_bayer_raw_develop_input(
      BayerRawDevelopInput self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_bayer_raw_develop_input(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_capture_delivery_options(
      CaptureDeliveryOptions self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_capture_delivery_options(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_capture_finishing(
      CaptureFinishing self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_capture_finishing(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_capture_timestamp(
      CaptureTimestamp self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_capture_timestamp(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_close_focus_handoff_request(
      CloseFocusHandoffRequest self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_close_focus_handoff_request(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_close_focus_handoff_result(
      CloseFocusHandoffResult self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_close_focus_handoff_result(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_color_curves_config(
      ColorCurvesConfig self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_color_curves_config(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_composite_frames_request(
      CompositeFramesRequest self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_composite_frames_request(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_developed_frame_manifest(
      DevelopedFrameManifest self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_developed_frame_manifest(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_f_32(double self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_f_64(double self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_64(self, serializer);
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
  void sse_encode_box_autoadd_frame_scopes(
      FrameScopes self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_frame_scopes(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_frb_interactive_lod_mode(
      FrbInteractiveLodMode self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_frb_interactive_lod_mode(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_frb_lut_export_qa_summary(
      FrbLutExportQaSummary self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_frb_lut_export_qa_summary(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_frb_lut_export_request(
      FrbLutExportRequest self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_frb_lut_export_request(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_frb_photo_edit_document(
      FrbPhotoEditDocument self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_frb_photo_edit_document(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_frb_recipe_modifier(
      FrbRecipeModifier self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_frb_recipe_modifier(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_frb_saved_filter_stack_document(
      FrbSavedFilterStackDocument self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_frb_saved_filter_stack_document(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_freeform_spline_curve(
      FreeformSplineCurve self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_freeform_spline_curve(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_gps_coordinates(
      GpsCoordinates self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_gps_coordinates(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_graduated_nd_recipe(
      GraduatedNdRecipe self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_graduated_nd_recipe(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_gravity_vector(
      GravityVector self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_gravity_vector(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_horizon_level_state(
      HorizonLevelState self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_horizon_level_state(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_imu_orientation_state(
      ImuOrientationState self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_imu_orientation_state(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_imu_sample_input(
      ImuSampleInput self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_imu_sample_input(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_lens_route(
      LensRoute self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_lens_route(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_live_viewfinder_frame_request(
      LiveViewfinderFrameRequest self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_live_viewfinder_frame_request(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_local_laplacian_config(
      LocalLaplacianConfig self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_local_laplacian_config(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_metered_exposure_input(
      MeteredExposureInput self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_metered_exposure_input(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_negative_scan_config(
      NegativeScanConfig self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_negative_scan_config(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_photo_frame_spec(
      PhotoFrameSpec self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_photo_frame_spec(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_photo_metadata_restamp_request(
      PhotoMetadataRestampRequest self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_photo_metadata_restamp_request(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_preview_exposure_match(
      PreviewExposureMatch self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_preview_exposure_match(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_qr_scan_detection(
      QrScanDetection self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_qr_scan_detection(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_raw_metadata_info(
      RawMetadataInfo self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_raw_metadata_info(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_roll_character(
      RollCharacter self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_roll_character(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_sensor_exposure_capabilities(
      SensorExposureCapabilities self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_sensor_exposure_capabilities(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_spectral_custom_filter(
      SpectralCustomFilter self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_spectral_custom_filter(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_spectral_enlarger_config(
      SpectralEnlargerConfig self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_spectral_enlarger_config(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_u_32(int self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_32(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_u_64(BigInt self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_64(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_view_point(
      ViewPoint self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_view_point(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_view_transform(
      ViewTransform self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_view_transform(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_web_auto_exposure_input(
      WebAutoExposureInput self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_web_auto_exposure_input(self, serializer);
  }

  @protected
  void sse_encode_camera_lens_routing_candidate(
      CameraLensRoutingCandidate self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_String(self.cameraId, serializer);
    sse_encode_f_64(self.equivalentFocalMm, serializer);
    sse_encode_f_64(self.effectiveMegapixels, serializer);
    sse_encode_opt_box_autoadd_f_64(self.minFocusDistanceDiopters, serializer);
  }

  @protected
  void sse_encode_capture_delivery_options(
      CaptureDeliveryOptions self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_photo_delivery_format(self.format, serializer);
    sse_encode_u_8(self.quality, serializer);
    sse_encode_opt_box_autoadd_capture_timestamp(
        self.captureTimestamp, serializer);
  }

  @protected
  void sse_encode_capture_error(CaptureError self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_capture_error_kind(self.kind, serializer);
    sse_encode_String(self.detail, serializer);
  }

  @protected
  void sse_encode_capture_error_kind(
      CaptureErrorKind self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_capture_finishing(
      CaptureFinishing self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_framing_spec(self.framing, serializer);
    sse_encode_tiff_orientation(self.orientation, serializer);
    sse_encode_output_resolution(self.output, serializer);
    sse_encode_opt_box_autoadd_gps_coordinates(self.gps, serializer);
    sse_encode_opt_box_autoadd_preview_exposure_match(
        self.previewExposureMatch, serializer);
  }

  @protected
  void sse_encode_capture_orientation(
      CaptureOrientation self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_capture_tier(CaptureTier self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_capture_timestamp(
      CaptureTimestamp self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_64(self.unixEpochMs, serializer);
    sse_encode_i_16(self.utcOffsetMinutes, serializer);
  }

  @protected
  void sse_encode_channel_isolation_mode(
      ChannelIsolationMode self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_close_focus_handoff_request(
      CloseFocusHandoffRequest self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_bool(self.isRearCamera, serializer);
    sse_encode_String(self.sourceCameraId, serializer);
    sse_encode_opt_String(self.defaultMainCameraId, serializer);
    sse_encode_opt_box_autoadd_f_64(self.framedFocalMmOverride, serializer);
    sse_encode_list_camera_lens_routing_candidate(self.candidates, serializer);
    sse_encode_opt_box_autoadd_f_64(self.focusDistanceM, serializer);
    sse_encode_opt_box_autoadd_f_64(self.sensorDiopters, serializer);
  }

  @protected
  void sse_encode_close_focus_handoff_result(
      CloseFocusHandoffResult self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_String(self.targetCameraId, serializer);
    sse_encode_f_64(self.targetEquivalentFocalMm, serializer);
    sse_encode_f_64(self.cropFactor, serializer);
    sse_encode_f_64(self.exitDistanceM, serializer);
    sse_encode_bool(self.isTeleCloseFocus, serializer);
    sse_encode_opt_box_autoadd_f_64(self.minTriggerDiopters, serializer);
    sse_encode_bool(self.shouldEnter, serializer);
    sse_encode_bool(self.shouldExit, serializer);
  }

  @protected
  void sse_encode_color_balance_three_way(
      ColorBalanceThreeWay self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.shadowLuma, serializer);
    sse_encode_f_32(self.midtoneHueDeg, serializer);
    sse_encode_f_32(self.midtoneSaturation, serializer);
    sse_encode_f_32(self.midtoneLuma, serializer);
    sse_encode_f_32(self.highlightLuma, serializer);
  }

  @protected
  void sse_encode_color_curves_config(
      ColorCurvesConfig self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_opt_box_autoadd_freeform_spline_curve(
        self.masterLuma, serializer);
    sse_encode_opt_box_autoadd_freeform_spline_curve(self.red, serializer);
    sse_encode_opt_box_autoadd_freeform_spline_curve(self.green, serializer);
    sse_encode_opt_box_autoadd_freeform_spline_curve(self.blue, serializer);
    sse_encode_opt_f_32_array_8(self.chromaByLuma, serializer);
    sse_encode_opt_f_32_array_8(self.chromaByChroma, serializer);
    sse_encode_f_32(self.guidedOklabChromaSmooth, serializer);
  }

  @protected
  void sse_encode_composite_frames_request(
      CompositeFramesRequest self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_list_list_prim_u_8_strict(self.frames, serializer);
    sse_encode_multi_exposure_blend_mode(self.blendMode, serializer);
    sse_encode_bool(self.autoEv, serializer);
    sse_encode_film_recipe(self.recipe, serializer);
    sse_encode_opt_box_autoadd_film_stock_id(self.stockId, serializer);
    sse_encode_photo_delivery_format(self.format, serializer);
    sse_encode_u_8(self.quality, serializer);
  }

  @protected
  void sse_encode_cross_process_mode(
      CrossProcessMode self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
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
  void sse_encode_darkroom_toner(DarkroomToner self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_decoded_rgb_bmp_frame(
      DecodedRgbBmpFrame self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_list_prim_u_8_strict(self.rgbBytes, serializer);
    sse_encode_u_32(self.width, serializer);
    sse_encode_u_32(self.height, serializer);
  }

  @protected
  void sse_encode_dehaze_mode(DehazeMode self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_delivered_capture_file(
      DeliveredCaptureFile self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_developed_capture_file(self.developed, serializer);
    sse_encode_photo_delivery_format(self.deliveryFormat, serializer);
    sse_encode_opt_box_autoadd_capture_timestamp(
        self.captureTimestamp, serializer);
    sse_encode_opt_box_autoadd_archival_dng_report(
        self.sourceDngArchival, serializer);
  }

  @protected
  void sse_encode_depth_of_field_zone(
      DepthOfFieldZone self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.nearLimitM, serializer);
    sse_encode_f_32(self.farLimitM, serializer);
    sse_encode_f_32(self.hyperfocalDistanceM, serializer);
  }

  @protected
  void sse_encode_developed_capture_file(
      DevelopedCaptureFile self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_String(self.outputJpegPath, serializer);
    sse_encode_opt_String(self.outputDngPath, serializer);
    sse_encode_list_prim_u_8_strict(self.previewJpegBytes, serializer);
    sse_encode_list_prim_u_8_strict(self.ungradedPreviewJpegBytes, serializer);
    sse_encode_capture_tier(self.tier, serializer);
    sse_encode_finishing_plan(self.plan, serializer);
    sse_encode_developed_frame_manifest(self.manifest, serializer);
    sse_encode_f_32(self.exposureMatchEv, serializer);
    sse_encode_f_32(self.contrastMatchDelta, serializer);
  }

  @protected
  void sse_encode_developed_frame_manifest(
      DevelopedFrameManifest self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_32(self.formatVersion, serializer);
    sse_encode_u_32(self.width, serializer);
    sse_encode_u_32(self.height, serializer);
    sse_encode_String(self.executionBackend, serializer);
    sse_encode_f_32(self.processingTimeMs, serializer);
    sse_encode_frame_scopes(self.scopes, serializer);
    sse_encode_opt_box_autoadd_raw_metadata_info(self.rawMetadata, serializer);
    sse_encode_opt_box_autoadd_gps_coordinates(self.gps, serializer);
    sse_encode_opt_String(self.stackId, serializer);
    sse_encode_opt_String(self.rawOwnerId, serializer);
    sse_encode_u_32(self.renderOrdinal, serializer);
    sse_encode_bool(self.isRawOnly, serializer);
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
  void sse_encode_dir_coupler_mode(
      DirCouplerMode self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_dng_preview_session_info(
      DngPreviewSessionInfo self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_64(self.sessionId, serializer);
    sse_encode_u_32(self.width, serializer);
    sse_encode_u_32(self.height, serializer);
    sse_encode_u_32(self.orientationDegrees, serializer);
  }

  @protected
  void sse_encode_encoded_image_header_info(
      EncodedImageHeaderInfo self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_String(self.ext, serializer);
    sse_encode_String(self.originalSuffix, serializer);
    sse_encode_String(self.mimeType, serializer);
    sse_encode_u_32(self.width, serializer);
    sse_encode_u_32(self.height, serializer);
    sse_encode_bool(self.isJpeg, serializer);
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
  void sse_encode_exposure_control_mode(
      ExposureControlMode self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_extracted_photo_look(
      ExtractedPhotoLook self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_film_recipe(self.recipe, serializer);
    sse_encode_String(self.cubeLutText, serializer);
    sse_encode_String(self.shadowSwatchHex, serializer);
    sse_encode_String(self.midtoneSwatchHex, serializer);
    sse_encode_String(self.highlightSwatchHex, serializer);
    sse_encode_list_String(self.paletteHexes, serializer);
    sse_encode_String(self.summary, serializer);
    sse_encode_f_32(self.estimatedContrast, serializer);
    sse_encode_f_32(self.estimatedSaturation, serializer);
    sse_encode_f_32(self.estimatedGrain, serializer);
  }

  @protected
  void sse_encode_f_32(double self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    serializer.buffer.putFloat32(self);
  }

  @protected
  void sse_encode_f_32_array_3(F32Array3 self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_list_prim_f_32_strict(self.inner, serializer);
  }

  @protected
  void sse_encode_f_32_array_4(F32Array4 self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_list_prim_f_32_strict(self.inner, serializer);
  }

  @protected
  void sse_encode_f_32_array_8(F32Array8 self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_list_prim_f_32_strict(self.inner, serializer);
  }

  @protected
  void sse_encode_f_64(double self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    serializer.buffer.putFloat64(self);
  }

  @protected
  void sse_encode_film_expiry(FilmExpiry self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_film_format_gauge(
      FilmFormatGauge self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }
}
