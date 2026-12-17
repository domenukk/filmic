// GENERATED PART FILE - DO NOT EDIT
// ignore_for_file: unused_import, unused_element, unnecessary_import, duplicate_ignore, invalid_use_of_internal_member, annotate_overrides, non_constant_identifier_names, curly_braces_in_flow_control_structures, prefer_const_literals_to_create_immutables, unused_field

part of 'frb_generated.dart';

abstract class RustLibApiImplDco extends RustLibApiImplPlatform
    implements RustLibApi {
  RustLibApiImplDco({
    required super.handler,
    required super.wire,
    required super.generalizedFrbRustBinding,
    required super.portManager,
  });

  @protected
  String dco_decode_String(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as String;
  }

  @protected
  AfSubjectLockRequest dco_decode_af_subject_lock_request(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 7)
      throw Exception('unexpected arr length: expect 7 but see ${arr.length}');
    return AfSubjectLockRequest(
      width: dco_decode_u_32(arr[0]),
      height: dco_decode_u_32(arr[1]),
      mode: dco_decode_af_tracking_mode(arr[2]),
      centerXNorm: dco_decode_f_32(arr[3]),
      centerYNorm: dco_decode_f_32(arr[4]),
      widthNorm: dco_decode_f_32(arr[5]),
      heightNorm: dco_decode_f_32(arr[6]),
    );
  }

  @protected
  AfTrackingMode dco_decode_af_tracking_mode(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return AfTrackingMode.values[raw as int];
  }

  @protected
  AfTrackingRequest dco_decode_af_tracking_request(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 12)
      throw Exception('unexpected arr length: expect 12 but see ${arr.length}');
    return AfTrackingRequest(
      mode: dco_decode_af_tracking_mode(arr[0]),
      width: dco_decode_u_32(arr[1]),
      height: dco_decode_u_32(arr[2]),
      hardwareFaces: dco_decode_list_hardware_face_rect(arr[3]),
      hasAnchorPoint: dco_decode_bool(arr[4]),
      anchorXNorm: dco_decode_f_32(arr[5]),
      anchorYNorm: dco_decode_f_32(arr[6]),
      hasPreviousTrack: dco_decode_bool(arr[7]),
      prevCenterXNorm: dco_decode_f_32(arr[8]),
      prevCenterYNorm: dco_decode_f_32(arr[9]),
      prevWidthNorm: dco_decode_f_32(arr[10]),
      prevHeightNorm: dco_decode_f_32(arr[11]),
    );
  }

  @protected
  AfTrackingUpdate dco_decode_af_tracking_update(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 9)
      throw Exception('unexpected arr length: expect 9 but see ${arr.length}');
    return AfTrackingUpdate(
      mode: dco_decode_af_tracking_mode(arr[0]),
      subjectKind: dco_decode_tracked_subject_kind(arr[1]),
      trackingLocked: dco_decode_bool(arr[2]),
      centerXNorm: dco_decode_f_32(arr[3]),
      centerYNorm: dco_decode_f_32(arr[4]),
      widthNorm: dco_decode_f_32(arr[5]),
      heightNorm: dco_decode_f_32(arr[6]),
      confidence: dco_decode_f_32(arr[7]),
      estimatedDistanceM: dco_decode_f_32(arr[8]),
    );
  }

  @protected
  AnamorphicCoating dco_decode_anamorphic_coating(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return AnamorphicCoating.values[raw as int];
  }

  @protected
  AnamorphicDesqueeze dco_decode_anamorphic_desqueeze(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return AnamorphicDesqueeze.values[raw as int];
  }

  @protected
  ApertureBladeCount dco_decode_aperture_blade_count(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return ApertureBladeCount.values[raw as int];
  }

  @protected
  ArchivalDngOutcome dco_decode_archival_dng_outcome(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return ArchivalDngOutcome.values[raw as int];
  }

  @protected
  ArchivalDngReport dco_decode_archival_dng_report(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 3)
      throw Exception('unexpected arr length: expect 3 but see ${arr.length}');
    return ArchivalDngReport(
      outcome: dco_decode_archival_dng_outcome(arr[0]),
      originalBytes: dco_decode_u_64(arr[1]),
      archivedBytes: dco_decode_u_64(arr[2]),
    );
  }

  @protected
  AspectFrame dco_decode_aspect_frame(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return AspectFrame.values[raw as int];
  }

  @protected
  AutoExposureLimits dco_decode_auto_exposure_limits(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 5)
      throw Exception('unexpected arr length: expect 5 but see ${arr.length}');
    return AutoExposureLimits(
      minIso: dco_decode_u_32(arr[0]),
      maxIso: dco_decode_u_32(arr[1]),
      minShutterSpeedS: dco_decode_f_64(arr[2]),
      maxShutterSpeedS: dco_decode_f_64(arr[3]),
      reciprocalFocalMinShutter: dco_decode_bool(arr[4]),
    );
  }

  @protected
  AutoExposureReadoutInput dco_decode_auto_exposure_readout_input(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 8)
      throw Exception('unexpected arr length: expect 8 but see ${arr.length}');
    return AutoExposureReadoutInput(
      rawIso: dco_decode_u_32(arr[0]),
      rawShutterS: dco_decode_f_64(arr[1]),
      prevDisplayIso: dco_decode_u_32(arr[2]),
      prevDisplayShutterS: dco_decode_f_64(arr[3]),
      elapsedSinceIsoChangeMs: dco_decode_u_32(arr[4]),
      elapsedSinceShutterChangeMs: dco_decode_u_32(arr[5]),
      limits: dco_decode_auto_exposure_limits(arr[6]),
      focalLengthMm: dco_decode_f_32(arr[7]),
    );
  }

  @protected
  AutoGeometrySuggestion dco_decode_auto_geometry_suggestion(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 3)
      throw Exception('unexpected arr length: expect 3 but see ${arr.length}');
    return AutoGeometrySuggestion(
      horizonRollDeg: dco_decode_f_32(arr[0]),
      keystonePitch: dco_decode_f_32(arr[1]),
      confidence: dco_decode_f_32(arr[2]),
    );
  }

  @protected
  AutoSolveKind dco_decode_auto_solve_kind(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return AutoSolveKind.values[raw as int];
  }

  @protected
  AutoSolveResult dco_decode_auto_solve_result(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 15)
      throw Exception('unexpected arr length: expect 15 but see ${arr.length}');
    return AutoSolveResult(
      kind: dco_decode_auto_solve_kind(arr[0]),
      temperatureK: dco_decode_f_32(arr[1]),
      tint: dco_decode_f_32(arr[2]),
      exposureCompensation: dco_decode_f_32(arr[3]),
      highlightRolloff: dco_decode_f_32(arr[4]),
      shadowLift: dco_decode_f_32(arr[5]),
      denoiseLuma: dco_decode_f_32(arr[6]),
      denoiseChroma: dco_decode_f_32(arr[7]),
      horizonRollDeg: dco_decode_f_32(arr[8]),
      keystonePitch: dco_decode_f_32(arr[9]),
      addedDustSpots: dco_decode_u_32(arr[10]),
      negativeScanConfig:
          dco_decode_opt_box_autoadd_negative_scan_config(arr[11]),
      confidence: dco_decode_f_32(arr[12]),
      sampledFrameCount: dco_decode_u_32(arr[13]),
      summary: dco_decode_String(arr[14]),
    );
  }

  @protected
  AwbAlgorithm dco_decode_awb_algorithm(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return AwbAlgorithm.values[raw as int];
  }

  @protected
  AwbTelemetry dco_decode_awb_telemetry(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 5)
      throw Exception('unexpected arr length: expect 5 but see ${arr.length}');
    return AwbTelemetry(
      rGain: dco_decode_f_32(arr[0]),
      gGain: dco_decode_f_32(arr[1]),
      bGain: dco_decode_f_32(arr[2]),
      estimatedTemperatureK: dco_decode_f_32(arr[3]),
      estimatedTint: dco_decode_f_32(arr[4]),
    );
  }

  @protected
  BayerRawDevelopInput dco_decode_bayer_raw_develop_input(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 8)
      throw Exception('unexpected arr length: expect 8 but see ${arr.length}');
    return BayerRawDevelopInput(
      rawBytes: dco_decode_list_prim_u_8_strict(arr[0]),
      width: dco_decode_u_32(arr[1]),
      height: dco_decode_u_32(arr[2]),
      recipe: dco_decode_film_recipe(arr[3]),
      stockId: dco_decode_opt_box_autoadd_film_stock_id(arr[4]),
      format: dco_decode_photo_delivery_format(arr[5]),
      quality: dco_decode_u_8(arr[6]),
      includeDng: dco_decode_bool(arr[7]),
    );
  }

  @protected
  BleachBypassMode dco_decode_bleach_bypass_mode(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return BleachBypassMode.values[raw as int];
  }

  @protected
  bool dco_decode_bool(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as bool;
  }

  @protected
  BoundedExposureResult dco_decode_bounded_exposure_result(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 6)
      throw Exception('unexpected arr length: expect 6 but see ${arr.length}');
    return BoundedExposureResult(
      shutterSpeedS: dco_decode_f_64(arr[0]),
      exposureTimeNs: dco_decode_u_64(arr[1]),
      iso: dco_decode_u_32(arr[2]),
      clampedIso: dco_decode_bool(arr[3]),
      clampedShutter: dco_decode_bool(arr[4]),
      residualEvOffset: dco_decode_f_32(arr[5]),
    );
  }

  @protected
  AfSubjectLockRequest dco_decode_box_autoadd_af_subject_lock_request(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_af_subject_lock_request(raw);
  }

  @protected
  AfTrackingRequest dco_decode_box_autoadd_af_tracking_request(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_af_tracking_request(raw);
  }

  @protected
  ArchivalDngReport dco_decode_box_autoadd_archival_dng_report(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_archival_dng_report(raw);
  }

  @protected
  AutoExposureLimits dco_decode_box_autoadd_auto_exposure_limits(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_auto_exposure_limits(raw);
  }

  @protected
  AutoExposureReadoutInput dco_decode_box_autoadd_auto_exposure_readout_input(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_auto_exposure_readout_input(raw);
  }

  @protected
  BayerRawDevelopInput dco_decode_box_autoadd_bayer_raw_develop_input(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_bayer_raw_develop_input(raw);
  }

  @protected
  CaptureDeliveryOptions dco_decode_box_autoadd_capture_delivery_options(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_capture_delivery_options(raw);
  }

  @protected
  CaptureFinishing dco_decode_box_autoadd_capture_finishing(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_capture_finishing(raw);
  }

  @protected
  CaptureTimestamp dco_decode_box_autoadd_capture_timestamp(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_capture_timestamp(raw);
  }

  @protected
  CloseFocusHandoffRequest dco_decode_box_autoadd_close_focus_handoff_request(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_close_focus_handoff_request(raw);
  }

  @protected
  CloseFocusHandoffResult dco_decode_box_autoadd_close_focus_handoff_result(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_close_focus_handoff_result(raw);
  }

  @protected
  ColorCurvesConfig dco_decode_box_autoadd_color_curves_config(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_color_curves_config(raw);
  }

  @protected
  CompositeFramesRequest dco_decode_box_autoadd_composite_frames_request(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_composite_frames_request(raw);
  }

  @protected
  DevelopedFrameManifest dco_decode_box_autoadd_developed_frame_manifest(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_developed_frame_manifest(raw);
  }

  @protected
  double dco_decode_box_autoadd_f_32(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as double;
  }

  @protected
  double dco_decode_box_autoadd_f_64(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as double;
  }

  @protected
  FilmRecipe dco_decode_box_autoadd_film_recipe(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_film_recipe(raw);
  }

  @protected
  FilmStockId dco_decode_box_autoadd_film_stock_id(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_film_stock_id(raw);
  }

  @protected
  FrameScopes dco_decode_box_autoadd_frame_scopes(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_frame_scopes(raw);
  }

  @protected
  FrbInteractiveLodMode dco_decode_box_autoadd_frb_interactive_lod_mode(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_frb_interactive_lod_mode(raw);
  }

  @protected
  FrbLutExportQaSummary dco_decode_box_autoadd_frb_lut_export_qa_summary(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_frb_lut_export_qa_summary(raw);
  }

  @protected
  FrbLutExportRequest dco_decode_box_autoadd_frb_lut_export_request(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_frb_lut_export_request(raw);
  }

  @protected
  FrbPhotoEditDocument dco_decode_box_autoadd_frb_photo_edit_document(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_frb_photo_edit_document(raw);
  }

  @protected
  FrbRecipeModifier dco_decode_box_autoadd_frb_recipe_modifier(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_frb_recipe_modifier(raw);
  }

  @protected
  FreeformSplineCurve dco_decode_box_autoadd_freeform_spline_curve(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_freeform_spline_curve(raw);
  }

  @protected
  GpsCoordinates dco_decode_box_autoadd_gps_coordinates(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_gps_coordinates(raw);
  }

  @protected
  GraduatedNdRecipe dco_decode_box_autoadd_graduated_nd_recipe(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_graduated_nd_recipe(raw);
  }

  @protected
  GravityVector dco_decode_box_autoadd_gravity_vector(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_gravity_vector(raw);
  }

  @protected
  HorizonLevelState dco_decode_box_autoadd_horizon_level_state(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_horizon_level_state(raw);
  }

  @protected
  ImuOrientationState dco_decode_box_autoadd_imu_orientation_state(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_imu_orientation_state(raw);
  }

  @protected
  ImuSampleInput dco_decode_box_autoadd_imu_sample_input(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_imu_sample_input(raw);
  }

  @protected
  LensRoute dco_decode_box_autoadd_lens_route(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_lens_route(raw);
  }

  @protected
  LocalLaplacianConfig dco_decode_box_autoadd_local_laplacian_config(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_local_laplacian_config(raw);
  }

  @protected
  MeteredExposureInput dco_decode_box_autoadd_metered_exposure_input(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_metered_exposure_input(raw);
  }

  @protected
  NegativeScanConfig dco_decode_box_autoadd_negative_scan_config(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_negative_scan_config(raw);
  }

  @protected
  PhotoFrameSpec dco_decode_box_autoadd_photo_frame_spec(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_photo_frame_spec(raw);
  }

  @protected
  PreviewExposureMatch dco_decode_box_autoadd_preview_exposure_match(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_preview_exposure_match(raw);
  }

  @protected
  QrScanDetection dco_decode_box_autoadd_qr_scan_detection(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_qr_scan_detection(raw);
  }

  @protected
  RawMetadataInfo dco_decode_box_autoadd_raw_metadata_info(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_raw_metadata_info(raw);
  }

  @protected
  RollCharacter dco_decode_box_autoadd_roll_character(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_roll_character(raw);
  }

  @protected
  SpectralCustomFilter dco_decode_box_autoadd_spectral_custom_filter(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_spectral_custom_filter(raw);
  }

  @protected
  SpectralEnlargerConfig dco_decode_box_autoadd_spectral_enlarger_config(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_spectral_enlarger_config(raw);
  }

  @protected
  int dco_decode_box_autoadd_u_32(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as int;
  }

  @protected
  BigInt dco_decode_box_autoadd_u_64(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_u_64(raw);
  }

  @protected
  ViewPoint dco_decode_box_autoadd_view_point(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_view_point(raw);
  }

  @protected
  ViewTransform dco_decode_box_autoadd_view_transform(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_view_transform(raw);
  }

  @protected
  WebAutoExposureInput dco_decode_box_autoadd_web_auto_exposure_input(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_web_auto_exposure_input(raw);
  }

  @protected
  CameraLensRoutingCandidate dco_decode_camera_lens_routing_candidate(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 4)
      throw Exception('unexpected arr length: expect 4 but see ${arr.length}');
    return CameraLensRoutingCandidate(
      cameraId: dco_decode_String(arr[0]),
      equivalentFocalMm: dco_decode_f_64(arr[1]),
      effectiveMegapixels: dco_decode_f_64(arr[2]),
      minFocusDistanceDiopters: dco_decode_opt_box_autoadd_f_64(arr[3]),
    );
  }

  @protected
  CaptureDeliveryOptions dco_decode_capture_delivery_options(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 3)
      throw Exception('unexpected arr length: expect 3 but see ${arr.length}');
    return CaptureDeliveryOptions(
      format: dco_decode_photo_delivery_format(arr[0]),
      quality: dco_decode_u_8(arr[1]),
      captureTimestamp: dco_decode_opt_box_autoadd_capture_timestamp(arr[2]),
    );
  }

  @protected
  CaptureError dco_decode_capture_error(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 2)
      throw Exception('unexpected arr length: expect 2 but see ${arr.length}');
    return CaptureError(
      kind: dco_decode_capture_error_kind(arr[0]),
      detail: dco_decode_String(arr[1]),
    );
  }

  @protected
  CaptureErrorKind dco_decode_capture_error_kind(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return CaptureErrorKind.values[raw as int];
  }

  @protected
  CaptureFinishing dco_decode_capture_finishing(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 5)
      throw Exception('unexpected arr length: expect 5 but see ${arr.length}');
    return CaptureFinishing(
      framing: dco_decode_framing_spec(arr[0]),
      orientation: dco_decode_tiff_orientation(arr[1]),
      output: dco_decode_output_resolution(arr[2]),
      gps: dco_decode_opt_box_autoadd_gps_coordinates(arr[3]),
      previewExposureMatch:
          dco_decode_opt_box_autoadd_preview_exposure_match(arr[4]),
    );
  }

  @protected
  CaptureOrientation dco_decode_capture_orientation(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return CaptureOrientation.values[raw as int];
  }

  @protected
  CaptureTier dco_decode_capture_tier(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return CaptureTier.values[raw as int];
  }

  @protected
  CaptureTimestamp dco_decode_capture_timestamp(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 2)
      throw Exception('unexpected arr length: expect 2 but see ${arr.length}');
    return CaptureTimestamp(
      unixEpochMs: dco_decode_i_64(arr[0]),
      utcOffsetMinutes: dco_decode_i_16(arr[1]),
    );
  }

  @protected
  ChannelIsolationMode dco_decode_channel_isolation_mode(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return ChannelIsolationMode.values[raw as int];
  }

  @protected
  CloseFocusHandoffRequest dco_decode_close_focus_handoff_request(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 7)
      throw Exception('unexpected arr length: expect 7 but see ${arr.length}');
    return CloseFocusHandoffRequest(
      isRearCamera: dco_decode_bool(arr[0]),
      sourceCameraId: dco_decode_String(arr[1]),
      defaultMainCameraId: dco_decode_opt_String(arr[2]),
      framedFocalMmOverride: dco_decode_opt_box_autoadd_f_64(arr[3]),
      candidates: dco_decode_list_camera_lens_routing_candidate(arr[4]),
      focusDistanceM: dco_decode_opt_box_autoadd_f_64(arr[5]),
      sensorDiopters: dco_decode_opt_box_autoadd_f_64(arr[6]),
    );
  }

  @protected
  CloseFocusHandoffResult dco_decode_close_focus_handoff_result(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 8)
      throw Exception('unexpected arr length: expect 8 but see ${arr.length}');
    return CloseFocusHandoffResult(
      targetCameraId: dco_decode_String(arr[0]),
      targetEquivalentFocalMm: dco_decode_f_64(arr[1]),
      cropFactor: dco_decode_f_64(arr[2]),
      exitDistanceM: dco_decode_f_64(arr[3]),
      isTeleCloseFocus: dco_decode_bool(arr[4]),
      minTriggerDiopters: dco_decode_opt_box_autoadd_f_64(arr[5]),
      shouldEnter: dco_decode_bool(arr[6]),
      shouldExit: dco_decode_bool(arr[7]),
    );
  }

  @protected
  ColorBalanceThreeWay dco_decode_color_balance_three_way(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 5)
      throw Exception('unexpected arr length: expect 5 but see ${arr.length}');
    return ColorBalanceThreeWay(
      shadowLuma: dco_decode_f_32(arr[0]),
      midtoneHueDeg: dco_decode_f_32(arr[1]),
      midtoneSaturation: dco_decode_f_32(arr[2]),
      midtoneLuma: dco_decode_f_32(arr[3]),
      highlightLuma: dco_decode_f_32(arr[4]),
    );
  }

  @protected
  ColorCurvesConfig dco_decode_color_curves_config(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 7)
      throw Exception('unexpected arr length: expect 7 but see ${arr.length}');
    return ColorCurvesConfig(
      masterLuma: dco_decode_opt_box_autoadd_freeform_spline_curve(arr[0]),
      red: dco_decode_opt_box_autoadd_freeform_spline_curve(arr[1]),
      green: dco_decode_opt_box_autoadd_freeform_spline_curve(arr[2]),
      blue: dco_decode_opt_box_autoadd_freeform_spline_curve(arr[3]),
      chromaByLuma: dco_decode_opt_f_32_array_8(arr[4]),
      chromaByChroma: dco_decode_opt_f_32_array_8(arr[5]),
      guidedOklabChromaSmooth: dco_decode_f_32(arr[6]),
    );
  }

  @protected
  CompositeFramesRequest dco_decode_composite_frames_request(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 7)
      throw Exception('unexpected arr length: expect 7 but see ${arr.length}');
    return CompositeFramesRequest(
      frames: dco_decode_list_list_prim_u_8_strict(arr[0]),
      blendMode: dco_decode_multi_exposure_blend_mode(arr[1]),
      autoEv: dco_decode_bool(arr[2]),
      recipe: dco_decode_film_recipe(arr[3]),
      stockId: dco_decode_opt_box_autoadd_film_stock_id(arr[4]),
      format: dco_decode_photo_delivery_format(arr[5]),
      quality: dco_decode_u_8(arr[6]),
    );
  }

  @protected
  CrossProcessMode dco_decode_cross_process_mode(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return CrossProcessMode.values[raw as int];
  }

  @protected
  CustomLutSummary dco_decode_custom_lut_summary(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 5)
      throw Exception('unexpected arr length: expect 5 but see ${arr.length}');
    return CustomLutSummary(
      title: dco_decode_String(arr[0]),
      dimension: dco_decode_u_32(arr[1]),
      latticePoints: dco_decode_u_32(arr[2]),
      domainMin: dco_decode_list_prim_f_32_strict(arr[3]),
      domainMax: dco_decode_list_prim_f_32_strict(arr[4]),
    );
  }

  @protected
  DarkroomToner dco_decode_darkroom_toner(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return DarkroomToner.values[raw as int];
  }

  @protected
  DecodedRgbBmpFrame dco_decode_decoded_rgb_bmp_frame(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 3)
      throw Exception('unexpected arr length: expect 3 but see ${arr.length}');
    return DecodedRgbBmpFrame(
      rgbBytes: dco_decode_list_prim_u_8_strict(arr[0]),
      width: dco_decode_u_32(arr[1]),
      height: dco_decode_u_32(arr[2]),
    );
  }

  @protected
  DehazeMode dco_decode_dehaze_mode(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return DehazeMode.values[raw as int];
  }

  @protected
  DeliveredCaptureFile dco_decode_delivered_capture_file(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 4)
      throw Exception('unexpected arr length: expect 4 but see ${arr.length}');
    return DeliveredCaptureFile(
      developed: dco_decode_developed_capture_file(arr[0]),
      deliveryFormat: dco_decode_photo_delivery_format(arr[1]),
      captureTimestamp: dco_decode_opt_box_autoadd_capture_timestamp(arr[2]),
      sourceDngArchival: dco_decode_opt_box_autoadd_archival_dng_report(arr[3]),
    );
  }

  @protected
  DepthOfFieldZone dco_decode_depth_of_field_zone(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 3)
      throw Exception('unexpected arr length: expect 3 but see ${arr.length}');
    return DepthOfFieldZone(
      nearLimitM: dco_decode_f_32(arr[0]),
      farLimitM: dco_decode_f_32(arr[1]),
      hyperfocalDistanceM: dco_decode_f_32(arr[2]),
    );
  }

  @protected
  DevelopedCaptureFile dco_decode_developed_capture_file(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 9)
      throw Exception('unexpected arr length: expect 9 but see ${arr.length}');
    return DevelopedCaptureFile(
      outputJpegPath: dco_decode_String(arr[0]),
      outputDngPath: dco_decode_opt_String(arr[1]),
      previewJpegBytes: dco_decode_list_prim_u_8_strict(arr[2]),
      ungradedPreviewJpegBytes: dco_decode_list_prim_u_8_strict(arr[3]),
      tier: dco_decode_capture_tier(arr[4]),
      plan: dco_decode_finishing_plan(arr[5]),
      manifest: dco_decode_developed_frame_manifest(arr[6]),
      exposureMatchEv: dco_decode_f_32(arr[7]),
      contrastMatchDelta: dco_decode_f_32(arr[8]),
    );
  }

  @protected
  DevelopedFrameManifest dco_decode_developed_frame_manifest(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 12)
      throw Exception('unexpected arr length: expect 12 but see ${arr.length}');
    return DevelopedFrameManifest(
      formatVersion: dco_decode_u_32(arr[0]),
      width: dco_decode_u_32(arr[1]),
      height: dco_decode_u_32(arr[2]),
      executionBackend: dco_decode_String(arr[3]),
      processingTimeMs: dco_decode_f_32(arr[4]),
      scopes: dco_decode_frame_scopes(arr[5]),
      rawMetadata: dco_decode_opt_box_autoadd_raw_metadata_info(arr[6]),
      gps: dco_decode_opt_box_autoadd_gps_coordinates(arr[7]),
      stackId: dco_decode_opt_String(arr[8]),
      rawOwnerId: dco_decode_opt_String(arr[9]),
      renderOrdinal: dco_decode_u_32(arr[10]),
      isRawOnly: dco_decode_bool(arr[11]),
    );
  }

  @protected
  DevelopedPhotoResult dco_decode_developed_photo_result(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 9)
      throw Exception('unexpected arr length: expect 9 but see ${arr.length}');
    return DevelopedPhotoResult(
      width: dco_decode_u_32(arr[0]),
      height: dco_decode_u_32(arr[1]),
      jpegBytes: dco_decode_list_prim_u_8_strict(arr[2]),
      previewBmpBytes: dco_decode_list_prim_u_8_strict(arr[3]),
      ungradedBmpBytes: dco_decode_list_prim_u_8_strict(arr[4]),
      dngBytes: dco_decode_opt_list_prim_u_8_strict(arr[5]),
      scopes: dco_decode_frame_scopes(arr[6]),
      executionBackend: dco_decode_String(arr[7]),
      processingTimeMs: dco_decode_f_32(arr[8]),
    );
  }

  @protected
  DirCouplerMode dco_decode_dir_coupler_mode(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return DirCouplerMode.values[raw as int];
  }

  @protected
  DngPreviewSessionInfo dco_decode_dng_preview_session_info(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 4)
      throw Exception('unexpected arr length: expect 4 but see ${arr.length}');
    return DngPreviewSessionInfo(
      sessionId: dco_decode_u_64(arr[0]),
      width: dco_decode_u_32(arr[1]),
      height: dco_decode_u_32(arr[2]),
      orientationDegrees: dco_decode_u_32(arr[3]),
    );
  }

  @protected
  EncodedImageHeaderInfo dco_decode_encoded_image_header_info(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 6)
      throw Exception('unexpected arr length: expect 6 but see ${arr.length}');
    return EncodedImageHeaderInfo(
      ext: dco_decode_String(arr[0]),
      originalSuffix: dco_decode_String(arr[1]),
      mimeType: dco_decode_String(arr[2]),
      width: dco_decode_u_32(arr[3]),
      height: dco_decode_u_32(arr[4]),
      isJpeg: dco_decode_bool(arr[5]),
    );
  }

  @protected
  EngineStatusInfo dco_decode_engine_status_info(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 6)
      throw Exception('unexpected arr length: expect 6 but see ${arr.length}');
    return EngineStatusInfo(
      engineVersion: dco_decode_String(arr[0]),
      activeBackend: dco_decode_String(arr[1]),
      gpuAccelerated: dco_decode_bool(arr[2]),
      compiledKernelCount: dco_decode_u_32(arr[3]),
      filmStockCount: dco_decode_u_32(arr[4]),
      embeddedLutCount: dco_decode_u_32(arr[5]),
    );
  }

  @protected
  ExposureControlMode dco_decode_exposure_control_mode(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return ExposureControlMode.values[raw as int];
  }

  @protected
  ExtractedPhotoLook dco_decode_extracted_photo_look(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 10)
      throw Exception('unexpected arr length: expect 10 but see ${arr.length}');
    return ExtractedPhotoLook(
      recipe: dco_decode_film_recipe(arr[0]),
      cubeLutText: dco_decode_String(arr[1]),
      shadowSwatchHex: dco_decode_String(arr[2]),
      midtoneSwatchHex: dco_decode_String(arr[3]),
      highlightSwatchHex: dco_decode_String(arr[4]),
      paletteHexes: dco_decode_list_String(arr[5]),
      summary: dco_decode_String(arr[6]),
      estimatedContrast: dco_decode_f_32(arr[7]),
      estimatedSaturation: dco_decode_f_32(arr[8]),
      estimatedGrain: dco_decode_f_32(arr[9]),
    );
  }

  @protected
  double dco_decode_f_32(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as double;
  }

  @protected
  F32Array3 dco_decode_f_32_array_3(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return F32Array3(dco_decode_list_prim_f_32_strict(raw));
  }

  @protected
  F32Array4 dco_decode_f_32_array_4(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return F32Array4(dco_decode_list_prim_f_32_strict(raw));
  }

  @protected
  F32Array8 dco_decode_f_32_array_8(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return F32Array8(dco_decode_list_prim_f_32_strict(raw));
  }

  @protected
  double dco_decode_f_64(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as double;
  }

  @protected
  FilmExpiry dco_decode_film_expiry(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return FilmExpiry.values[raw as int];
  }

  @protected
  FilmFormatGauge dco_decode_film_format_gauge(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return FilmFormatGauge.values[raw as int];
  }
}
