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
  MonitoringOverlays sse_decode_monitoring_overlays(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_zebraStripesEnabled = sse_decode_bool(deserializer);
    var var_falseColorEnabled = sse_decode_bool(deserializer);
    var var_waveformEnabled = sse_decode_bool(deserializer);
    return MonitoringOverlays(
        zebraStripesEnabled: var_zebraStripesEnabled,
        falseColorEnabled: var_falseColorEnabled,
        waveformEnabled: var_waveformEnabled);
  }

  @protected
  MonoContrastFilter sse_decode_mono_contrast_filter(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return MonoContrastFilter.values[inner];
  }

  @protected
  MultiExposureBlendMode sse_decode_multi_exposure_blend_mode(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return MultiExposureBlendMode.values[inner];
  }

  @protected
  NegativeDevelopState sse_decode_negative_develop_state(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_iso = sse_decode_u_32(deserializer);
    var var_exposureTimeNs = sse_decode_u_64(deserializer);
    var var_blackLevel = sse_decode_f_32(deserializer);
    var var_dpcThreshold = sse_decode_f_32(deserializer);
    var var_gicThreshold = sse_decode_f_32(deserializer);
    var var_highlightReconstruct =
        sse_decode_highlight_reconstruct_config(deserializer);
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
        colorSlices: var_colorSlices);
  }

  @protected
  NegativeEmulsionProfile sse_decode_negative_emulsion_profile(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return NegativeEmulsionProfile.values[inner];
  }

  @protected
  NegativeScanConfig sse_decode_negative_scan_config(
      SseDeserializer deserializer) {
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
        paperShoulder: var_paperShoulder);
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
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_archival_dng_report(deserializer));
    } else {
      return null;
    }
  }

  @protected
  CaptureTimestamp? sse_decode_opt_box_autoadd_capture_timestamp(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_capture_timestamp(deserializer));
    } else {
      return null;
    }
  }

  @protected
  ColorCurvesConfig? sse_decode_opt_box_autoadd_color_curves_config(
      SseDeserializer deserializer) {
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
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_film_recipe(deserializer));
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
  FrameScopes? sse_decode_opt_box_autoadd_frame_scopes(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_frame_scopes(deserializer));
    } else {
      return null;
    }
  }

  @protected
  FrbLutExportQaSummary? sse_decode_opt_box_autoadd_frb_lut_export_qa_summary(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_frb_lut_export_qa_summary(deserializer));
    } else {
      return null;
    }
  }

  @protected
  FreeformSplineCurve? sse_decode_opt_box_autoadd_freeform_spline_curve(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_freeform_spline_curve(deserializer));
    } else {
      return null;
    }
  }

  @protected
  GpsCoordinates? sse_decode_opt_box_autoadd_gps_coordinates(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_gps_coordinates(deserializer));
    } else {
      return null;
    }
  }

  @protected
  GraduatedNdRecipe? sse_decode_opt_box_autoadd_graduated_nd_recipe(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_graduated_nd_recipe(deserializer));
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
  LocalLaplacianConfig? sse_decode_opt_box_autoadd_local_laplacian_config(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_local_laplacian_config(deserializer));
    } else {
      return null;
    }
  }

  @protected
  NegativeScanConfig? sse_decode_opt_box_autoadd_negative_scan_config(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_negative_scan_config(deserializer));
    } else {
      return null;
    }
  }

  @protected
  PreviewExposureMatch? sse_decode_opt_box_autoadd_preview_exposure_match(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_preview_exposure_match(deserializer));
    } else {
      return null;
    }
  }

  @protected
  QrScanDetection? sse_decode_opt_box_autoadd_qr_scan_detection(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_qr_scan_detection(deserializer));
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
  SpectralCustomFilter? sse_decode_opt_box_autoadd_spectral_custom_filter(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    if (sse_decode_bool(deserializer)) {
      return (sse_decode_box_autoadd_spectral_custom_filter(deserializer));
    } else {
      return null;
    }
  }

  @protected
  SpectralEnlargerConfig? sse_decode_opt_box_autoadd_spectral_enlarger_config(
      SseDeserializer deserializer) {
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
      SseDeserializer deserializer) {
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
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_make = sse_decode_opt_String(deserializer);
    var var_model = sse_decode_opt_String(deserializer);
    var var_lensModel = sse_decode_opt_String(deserializer);
    var var_apertureFNumber = sse_decode_opt_box_autoadd_f_64(deserializer);
    var var_iso = sse_decode_opt_box_autoadd_u_32(deserializer);
    var var_shutterSpeedS = sse_decode_opt_box_autoadd_f_64(deserializer);
    var var_focalLengthMm = sse_decode_opt_box_autoadd_f_64(deserializer);
    var var_focalLength35MmEquiv =
        sse_decode_opt_box_autoadd_f_64(deserializer);
    var var_effectiveFocalLengthMm =
        sse_decode_opt_box_autoadd_f_64(deserializer);
    var var_captureTimestamp =
        sse_decode_opt_box_autoadd_capture_timestamp(deserializer);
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
        gps: var_gps);
  }

  @protected
  PhotoAutoSolveOutcome sse_decode_photo_auto_solve_outcome(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_document = sse_decode_frb_photo_edit_document(deserializer);
    var var_compiledRecipe = sse_decode_film_recipe(deserializer);
    var var_result = sse_decode_auto_solve_result(deserializer);
    return PhotoAutoSolveOutcome(
        document: var_document,
        compiledRecipe: var_compiledRecipe,
        result: var_result);
  }

  @protected
  PhotoDeliveryFormat sse_decode_photo_delivery_format(
      SseDeserializer deserializer) {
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
        showCaptionLabel: var_showCaptionLabel);
  }

  @protected
  PhotoFrameStyle sse_decode_photo_frame_style(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return PhotoFrameStyle.values[inner];
  }

  @protected
  PhotoMetadataRestampRequest sse_decode_photo_metadata_restamp_request(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_make = sse_decode_String(deserializer);
    var var_model = sse_decode_String(deserializer);
    var var_lensModel = sse_decode_String(deserializer);
    var var_shutterSpeedS = sse_decode_f_64(deserializer);
    var var_iso = sse_decode_u_32(deserializer);
    var var_focalLengthMm = sse_decode_f_32(deserializer);
    var var_focalLength35MmEquiv = sse_decode_u_16(deserializer);
    var var_apertureFNumber = sse_decode_opt_box_autoadd_f_64(deserializer);
    var var_captureTimestamp =
        sse_decode_opt_box_autoadd_capture_timestamp(deserializer);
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
        stockId: var_stockId);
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
  PreviewExposureMatch sse_decode_preview_exposure_match(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_targetMeanLumaIre = sse_decode_f_32(deserializer);
    var var_previewRecipeOffsetEv = sse_decode_f_32(deserializer);
    var var_targetLumaStdIre = sse_decode_opt_box_autoadd_f_32(deserializer);
    return PreviewExposureMatch(
        targetMeanLumaIre: var_targetMeanLumaIre,
        previewRecipeOffsetEv: var_previewRecipeOffsetEv,
        targetLumaStdIre: var_targetLumaStdIre);
  }

  @protected
  PreviewFit sse_decode_preview_fit(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return PreviewFit.values[inner];
  }

  @protected
  PrintPaperProfile sse_decode_print_paper_profile(
      SseDeserializer deserializer) {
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
        boundsNorm: var_boundsNorm);
  }

  @protected
  RangefinderPatchState sse_decode_rangefinder_patch_state(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_offsetNorm = sse_decode_f_32(deserializer);
    var var_currentSharpness = sse_decode_f_32(deserializer);
    var var_peakSharpness = sse_decode_f_32(deserializer);
    var var_aligned = sse_decode_bool(deserializer);
    return RangefinderPatchState(
        offsetNorm: var_offsetNorm,
        currentSharpness: var_currentSharpness,
        peakSharpness: var_peakSharpness,
        aligned: var_aligned);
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
  RecipeCopyCategory sse_decode_recipe_copy_category(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return RecipeCopyCategory.values[inner];
  }

  @protected
  RecipeInputDomain sse_decode_recipe_input_domain(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return RecipeInputDomain.values[inner];
  }

  @protected
  RecipeQrCardStyle sse_decode_recipe_qr_card_style(
      SseDeserializer deserializer) {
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
        authenticLeader: var_authenticLeader);
  }

  @protected
  SampledPhotoColor sse_decode_sampled_photo_color(
      SseDeserializer deserializer) {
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
        suggestedTint: var_suggestedTint);
  }

  @protected
  SensorExposureCapabilities sse_decode_sensor_exposure_capabilities(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_minShutterS = sse_decode_f_64(deserializer);
    var var_maxShutterS = sse_decode_f_64(deserializer);
    var var_minIso = sse_decode_u_32(deserializer);
    var var_maxIso = sse_decode_u_32(deserializer);
    return SensorExposureCapabilities(
        minShutterS: var_minShutterS,
        maxShutterS: var_maxShutterS,
        minIso: var_minIso,
        maxIso: var_maxIso);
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
        normY: var_normY);
  }

  @protected
  SolarizationMode sse_decode_solarization_mode(SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return SolarizationMode.values[inner];
  }

  @protected
  SpectralCustomFilter sse_decode_spectral_custom_filter(
      SseDeserializer deserializer) {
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
        compensateExposure: var_compensateExposure);
  }

  @protected
  SpectralEmulsionMode sse_decode_spectral_emulsion_mode(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return SpectralEmulsionMode.values[inner];
  }

  @protected
  SpectralEnlargerConfig sse_decode_spectral_enlarger_config(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_filterC = sse_decode_f_32(deserializer);
    var var_filterM = sse_decode_f_32(deserializer);
    var var_filterY = sse_decode_f_32(deserializer);
    var var_preflashEv = sse_decode_f_32(deserializer);
    var var_printExposureEv = sse_decode_f_32(deserializer);
    var var_developerExhaustion = sse_decode_f_32(deserializer);
    var var_negativeProfile =
        sse_decode_negative_emulsion_profile(deserializer);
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
        printGlare: var_printGlare);
  }

  @protected
  SpectralFilterShape sse_decode_spectral_filter_shape(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return SpectralFilterShape.values[inner];
  }

  @protected
  SpectralGlassFilter sse_decode_spectral_glass_filter(
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var inner = sse_decode_i_32(deserializer);
    return SpectralGlassFilter.values[inner];
  }

  @protected
  SplineControlPoint sse_decode_spline_control_point(
      SseDeserializer deserializer) {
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
      SseDeserializer deserializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    var var_sourceDx = sse_decode_f_32(deserializer);
    var var_sourceDy = sse_decode_f_32(deserializer);
    var var_matchError = sse_decode_f_32(deserializer);
    return SpotHealOffsetSuggestion(
        sourceDx: var_sourceDx,
        sourceDy: var_sourceDy,
        matchError: var_matchError);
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
        mode: var_mode);
  }
}
