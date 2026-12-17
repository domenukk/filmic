// GENERATED PART FILE - DO NOT EDIT
// ignore_for_file: unused_import, unused_element, unnecessary_import, duplicate_ignore, invalid_use_of_internal_member, annotate_overrides, non_constant_identifier_names, curly_braces_in_flow_control_structures, prefer_const_literals_to_create_immutables, unused_field

part of 'frb_generated.dart';

abstract class RustLibApiImplSseEncode3 extends RustLibApiImplSseEncode2
    implements RustLibApi {
  RustLibApiImplSseEncode3({
    required super.handler,
    required super.wire,
    required super.generalizedFrbRustBinding,
    required super.portManager,
  });

  @protected
  void sse_encode_list_spline_control_point(
      List<SplineControlPoint> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    for (final item in self) {
      sse_encode_spline_control_point(item, serializer);
    }
  }

  @protected
  void sse_encode_list_spot_heal_stroke(
      List<SpotHealStroke> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    for (final item in self) {
      sse_encode_spot_heal_stroke(item, serializer);
    }
  }

  @protected
  void sse_encode_list_stock_catalog_thumbnail(
      List<StockCatalogThumbnail> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    for (final item in self) {
      sse_encode_stock_catalog_thumbnail(item, serializer);
    }
  }

  @protected
  void sse_encode_list_targeted_color_slice(
      List<TargetedColorSlice> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    for (final item in self) {
      sse_encode_targeted_color_slice(item, serializer);
    }
  }

  @protected
  void sse_encode_list_waveform_column(
      List<WaveformColumn> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    for (final item in self) {
      sse_encode_waveform_column(item, serializer);
    }
  }

  @protected
  void sse_encode_live_viewfinder_frame(
      LiveViewfinderFrame self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_32(self.width, serializer);
    sse_encode_u_32(self.height, serializer);
    sse_encode_list_prim_u_8_strict(self.gradedBmpBytes, serializer);
    sse_encode_list_prim_u_8_strict(self.ungradedBmpBytes, serializer);
    sse_encode_frame_scopes(self.scopes, serializer);
    sse_encode_String(self.executionBackend, serializer);
    sse_encode_f_32(self.processingTimeMs, serializer);
  }

  @protected
  void sse_encode_live_viewfinder_frame_request(
      LiveViewfinderFrameRequest self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_synthetic_scene_preset(self.scene, serializer);
    sse_encode_u_32(self.width, serializer);
    sse_encode_u_32(self.height, serializer);
    sse_encode_film_recipe(self.recipe, serializer);
    sse_encode_opt_box_autoadd_film_stock_id(self.stockId, serializer);
    sse_encode_u_32(self.iso, serializer);
    sse_encode_f_32(self.shutterSpeedS, serializer);
    sse_encode_f_32(self.focusDistanceM, serializer);
    sse_encode_f_32(self.timeSec, serializer);
    sse_encode_bool(self.useBayerRawPipeline, serializer);
  }

  @protected
  void sse_encode_local_adjustment_layer(
      LocalAdjustmentLayer self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_bool(self.enabled, serializer);
    sse_encode_local_mask_kind(self.kind, serializer);
    sse_encode_f_32(self.opacity, serializer);
    sse_encode_bool(self.invert, serializer);
    sse_encode_bool(self.showMaskOverlay, serializer);
    sse_encode_f_32(self.feather, serializer);
    sse_encode_f_32(self.selectivity, serializer);
    sse_encode_f_32(self.startX, serializer);
    sse_encode_f_32(self.startY, serializer);
    sse_encode_f_32(self.endX, serializer);
    sse_encode_f_32(self.endY, serializer);
    sse_encode_f_32(self.centerX, serializer);
    sse_encode_f_32(self.centerY, serializer);
    sse_encode_f_32(self.radiusX, serializer);
    sse_encode_f_32(self.radiusY, serializer);
    sse_encode_f_32(self.lumaMin, serializer);
    sse_encode_f_32(self.lumaMax, serializer);
    sse_encode_list_magic_mask_seed(self.seeds, serializer);
    sse_encode_f_32(self.exposureEv, serializer);
    sse_encode_f_32(self.contrast, serializer);
    sse_encode_f_32(self.highlights, serializer);
    sse_encode_f_32(self.shadows, serializer);
    sse_encode_f_32(self.tempShift, serializer);
    sse_encode_f_32(self.tintShift, serializer);
    sse_encode_f_32(self.saturation, serializer);
    sse_encode_f_32(self.clarity, serializer);
    sse_encode_f_32(self.dehaze, serializer);
  }

  @protected
  void sse_encode_local_contrast_mode(
      LocalContrastMode self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_local_laplacian_config(
      LocalLaplacianConfig self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.detailFine, serializer);
    sse_encode_f_32(self.detailMedium, serializer);
    sse_encode_f_32(self.detailCoarse, serializer);
    sse_encode_f_32(self.edgeSigma, serializer);
    sse_encode_f_32(self.shadowLift, serializer);
    sse_encode_f_32(self.highlightPull, serializer);
  }

  @protected
  void sse_encode_local_mask_kind(
      LocalMaskKind self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_loupe_roi_crop_result(
      LoupeRoiCropResult self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_32(self.width, serializer);
    sse_encode_u_32(self.height, serializer);
    sse_encode_u_32(self.fullWidth, serializer);
    sse_encode_u_32(self.fullHeight, serializer);
    sse_encode_list_prim_u_8_strict(self.bmpBytes, serializer);
  }

  @protected
  void sse_encode_lut_header_profile(
      LutHeaderProfile self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_lut_input_space(
      LutInputSpace self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_magic_mask_seed(
      MagicMaskSeed self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.x, serializer);
    sse_encode_f_32(self.y, serializer);
    sse_encode_bool(self.isPositive, serializer);
  }

  @protected
  void sse_encode_manifest_codec_error(
      ManifestCodecError self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_manifest_codec_error_kind(self.kind, serializer);
    sse_encode_String(self.detail, serializer);
  }

  @protected
  void sse_encode_manifest_codec_error_kind(
      ManifestCodecErrorKind self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_metered_exposure_input(
      MeteredExposureInput self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_64(self.shutterS, serializer);
    sse_encode_u_32(self.iso, serializer);
    sse_encode_f_32(self.focalLengthMm, serializer);
  }

  @protected
  void sse_encode_modifier_blend_mode(
      ModifierBlendMode self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_modifier_kind(ModifierKind self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_modifier_media_support(
      ModifierMediaSupport self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_modifier_stage_scope(
      ModifierStageScope self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_monitoring_overlays(
      MonitoringOverlays self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_bool(self.zebraStripesEnabled, serializer);
    sse_encode_bool(self.falseColorEnabled, serializer);
    sse_encode_bool(self.waveformEnabled, serializer);
  }

  @protected
  void sse_encode_mono_contrast_filter(
      MonoContrastFilter self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_multi_exposure_blend_mode(
      MultiExposureBlendMode self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_negative_develop_state(
      NegativeDevelopState self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_32(self.iso, serializer);
    sse_encode_u_64(self.exposureTimeNs, serializer);
    sse_encode_f_32(self.blackLevel, serializer);
    sse_encode_f_32(self.dpcThreshold, serializer);
    sse_encode_f_32(self.gicThreshold, serializer);
    sse_encode_highlight_reconstruct_config(
        self.highlightReconstruct, serializer);
    sse_encode_f_32(self.lensShadingR, serializer);
    sse_encode_f_32(self.lensShadingG, serializer);
    sse_encode_f_32(self.lensShadingB, serializer);
    sse_encode_f_32(self.facePriorityWeight, serializer);
    sse_encode_f_32(self.time, serializer);
    sse_encode_sensor_log_mode(self.logMode, serializer);
    sse_encode_recipe_input_domain(self.isRaw, serializer);
    sse_encode_output_color_space(self.colorSpace, serializer);
    sse_encode_bool(self.negativeScanInversion, serializer);
    sse_encode_opt_box_autoadd_negative_scan_config(
        self.negativeScanConfig, serializer);
    sse_encode_bool(self.smartAwb, serializer);
    sse_encode_f_32(self.temperature, serializer);
    sse_encode_f_32(self.tint, serializer);
    sse_encode_bool(self.smartExposure, serializer);
    sse_encode_f_32(self.exposureCompensation, serializer);
    sse_encode_f_32(self.shadowLift, serializer);
    sse_encode_f_32(self.highlightRolloff, serializer);
    sse_encode_f_32(self.hdrIntensity, serializer);
    sse_encode_f_32(self.localTonemapStrength, serializer);
    sse_encode_f_32(self.denoiseLuma, serializer);
    sse_encode_f_32(self.denoiseChroma, serializer);
    sse_encode_f_32(self.sharpening, serializer);
    sse_encode_f_32(self.captureSharpening, serializer);
    sse_encode_f_32(self.defringeAmount, serializer);
    sse_encode_f_32(self.moireSuppression, serializer);
    sse_encode_f_32(self.chromaticAberrationAmount, serializer);
    sse_encode_f_32(self.lensDistortionAmount, serializer);
    sse_encode_f_32(self.lensDistortionK2, serializer);
    sse_encode_lens_correction_mode(self.lensCorrection, serializer);
    sse_encode_framing_aspect_ratio(self.framingMask, serializer);
    sse_encode_framing_mask_opacity(self.framingMaskMode, serializer);
    sse_encode_anamorphic_desqueeze(self.desqueezeRatio, serializer);
    sse_encode_f_32(self.horizonRollDeg, serializer);
    sse_encode_f_32(self.keystonePitch, serializer);
    sse_encode_f_32(self.keystoneYaw, serializer);
    sse_encode_f_32(self.peakingSensitivity, serializer);
    sse_encode_focus_peaking_color(self.peakingColor, serializer);
    sse_encode_monitoring_overlays(self.overlays, serializer);
    sse_encode_list_spot_heal_stroke(self.spotHeals, serializer);
    sse_encode_list_local_adjustment_layer(self.localLayers, serializer);
    sse_encode_list_targeted_color_slice(self.colorSlices, serializer);
  }

  @protected
  void sse_encode_negative_emulsion_profile(
      NegativeEmulsionProfile self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_negative_scan_config(
      NegativeScanConfig self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_bool(self.enabled, serializer);
    sse_encode_f_32_array_3(self.dminRgb, serializer);
    sse_encode_f_32(self.densityOffset, serializer);
    sse_encode_f_32(self.dMax, serializer);
    sse_encode_f_32(self.paperGamma, serializer);
    sse_encode_f_32(self.printExposure, serializer);
    sse_encode_f_32(self.paperToe, serializer);
    sse_encode_f_32(self.paperShoulder, serializer);
  }

  @protected
  void sse_encode_opt_String(String? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_String(self, serializer);
    }
  }

  @protected
  void sse_encode_opt_box_autoadd_archival_dng_report(
      ArchivalDngReport? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_box_autoadd_archival_dng_report(self, serializer);
    }
  }

  @protected
  void sse_encode_opt_box_autoadd_capture_timestamp(
      CaptureTimestamp? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_box_autoadd_capture_timestamp(self, serializer);
    }
  }

  @protected
  void sse_encode_opt_box_autoadd_close_focus_handoff_result(
      CloseFocusHandoffResult? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_box_autoadd_close_focus_handoff_result(self, serializer);
    }
  }

  @protected
  void sse_encode_opt_box_autoadd_color_curves_config(
      ColorCurvesConfig? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_box_autoadd_color_curves_config(self, serializer);
    }
  }

  @protected
  void sse_encode_opt_box_autoadd_f_32(double? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_box_autoadd_f_32(self, serializer);
    }
  }

  @protected
  void sse_encode_opt_box_autoadd_f_64(double? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_box_autoadd_f_64(self, serializer);
    }
  }

  @protected
  void sse_encode_opt_box_autoadd_film_recipe(
      FilmRecipe? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_box_autoadd_film_recipe(self, serializer);
    }
  }

  @protected
  void sse_encode_opt_box_autoadd_film_stock_id(
      FilmStockId? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_box_autoadd_film_stock_id(self, serializer);
    }
  }

  @protected
  void sse_encode_opt_box_autoadd_frame_scopes(
      FrameScopes? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_box_autoadd_frame_scopes(self, serializer);
    }
  }

  @protected
  void sse_encode_opt_box_autoadd_frb_lut_export_qa_summary(
      FrbLutExportQaSummary? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_box_autoadd_frb_lut_export_qa_summary(self, serializer);
    }
  }

  @protected
  void sse_encode_opt_box_autoadd_freeform_spline_curve(
      FreeformSplineCurve? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_box_autoadd_freeform_spline_curve(self, serializer);
    }
  }

  @protected
  void sse_encode_opt_box_autoadd_gps_coordinates(
      GpsCoordinates? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_box_autoadd_gps_coordinates(self, serializer);
    }
  }

  @protected
  void sse_encode_opt_box_autoadd_graduated_nd_recipe(
      GraduatedNdRecipe? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_box_autoadd_graduated_nd_recipe(self, serializer);
    }
  }

  @protected
  void sse_encode_opt_box_autoadd_lens_route(
      LensRoute? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_box_autoadd_lens_route(self, serializer);
    }
  }

  @protected
  void sse_encode_opt_box_autoadd_local_laplacian_config(
      LocalLaplacianConfig? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_box_autoadd_local_laplacian_config(self, serializer);
    }
  }

  @protected
  void sse_encode_opt_box_autoadd_negative_scan_config(
      NegativeScanConfig? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_box_autoadd_negative_scan_config(self, serializer);
    }
  }

  @protected
  void sse_encode_opt_box_autoadd_preview_exposure_match(
      PreviewExposureMatch? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_box_autoadd_preview_exposure_match(self, serializer);
    }
  }

  @protected
  void sse_encode_opt_box_autoadd_qr_scan_detection(
      QrScanDetection? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_box_autoadd_qr_scan_detection(self, serializer);
    }
  }

  @protected
  void sse_encode_opt_box_autoadd_raw_metadata_info(
      RawMetadataInfo? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_box_autoadd_raw_metadata_info(self, serializer);
    }
  }

  @protected
  void sse_encode_opt_box_autoadd_spectral_custom_filter(
      SpectralCustomFilter? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_box_autoadd_spectral_custom_filter(self, serializer);
    }
  }

  @protected
  void sse_encode_opt_box_autoadd_spectral_enlarger_config(
      SpectralEnlargerConfig? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_box_autoadd_spectral_enlarger_config(self, serializer);
    }
  }

  @protected
  void sse_encode_opt_box_autoadd_u_32(int? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_box_autoadd_u_32(self, serializer);
    }
  }

  @protected
  void sse_encode_opt_box_autoadd_u_64(BigInt? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_box_autoadd_u_64(self, serializer);
    }
  }

  @protected
  void sse_encode_opt_f_32_array_8(F32Array8? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_f_32_array_8(self, serializer);
    }
  }

  @protected
  void sse_encode_opt_list_prim_u_8_strict(
      Uint8List? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_list_prim_u_8_strict(self, serializer);
    }
  }

  @protected
  void sse_encode_optical_mist_profile(
      OpticalMistProfile self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_output_color_space(
      OutputColorSpace self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_output_resolution(
      OutputResolution self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_parsed_photo_exif_info(
      ParsedPhotoExifInfo self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_opt_String(self.make, serializer);
    sse_encode_opt_String(self.model, serializer);
    sse_encode_opt_String(self.lensModel, serializer);
    sse_encode_opt_box_autoadd_f_64(self.apertureFNumber, serializer);
    sse_encode_opt_box_autoadd_u_32(self.iso, serializer);
    sse_encode_opt_box_autoadd_f_64(self.shutterSpeedS, serializer);
    sse_encode_opt_box_autoadd_f_64(self.focalLengthMm, serializer);
    sse_encode_opt_box_autoadd_f_64(self.focalLength35MmEquiv, serializer);
    sse_encode_opt_box_autoadd_f_64(self.effectiveFocalLengthMm, serializer);
    sse_encode_opt_box_autoadd_capture_timestamp(
        self.captureTimestamp, serializer);
    sse_encode_opt_box_autoadd_gps_coordinates(self.gps, serializer);
  }

  @protected
  void sse_encode_photo_auto_solve_outcome(
      PhotoAutoSolveOutcome self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_frb_photo_edit_document(self.document, serializer);
    sse_encode_film_recipe(self.compiledRecipe, serializer);
    sse_encode_auto_solve_result(self.result, serializer);
  }

  @protected
  void sse_encode_photo_delivery_format(
      PhotoDeliveryFormat self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_photo_frame_spec(
      PhotoFrameSpec self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_photo_frame_style(self.style, serializer);
    sse_encode_String(self.filmSimulation, serializer);
    sse_encode_String(self.stockCode, serializer);
    sse_encode_f_32(self.focalLengthMm, serializer);
    sse_encode_f_32(self.apertureFNumber, serializer);
    sse_encode_f_64(self.shutterSpeedS, serializer);
    sse_encode_u_32(self.iso, serializer);
    sse_encode_String(self.captionLabel, serializer);
    sse_encode_bool(self.showFilmSimulation, serializer);
    sse_encode_bool(self.showExposureMetadata, serializer);
    sse_encode_bool(self.showCaptionLabel, serializer);
  }

  @protected
  void sse_encode_photo_frame_style(
      PhotoFrameStyle self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_photo_metadata_restamp_request(
      PhotoMetadataRestampRequest self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_String(self.make, serializer);
    sse_encode_String(self.model, serializer);
    sse_encode_String(self.lensModel, serializer);
    sse_encode_f_64(self.shutterSpeedS, serializer);
    sse_encode_u_32(self.iso, serializer);
    sse_encode_f_32(self.focalLengthMm, serializer);
    sse_encode_u_16(self.focalLength35MmEquiv, serializer);
    sse_encode_opt_box_autoadd_f_64(self.apertureFNumber, serializer);
    sse_encode_opt_box_autoadd_capture_timestamp(
        self.captureTimestamp, serializer);
    sse_encode_opt_box_autoadd_gps_coordinates(self.gps, serializer);
    sse_encode_opt_String(self.userCaption, serializer);
    sse_encode_film_recipe(self.recipe, serializer);
    sse_encode_opt_box_autoadd_film_stock_id(self.stockId, serializer);
  }

  @protected
  void sse_encode_physical_camera(
      PhysicalCamera self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_String(self.cameraId, serializer);
    sse_encode_f_32(self.focalLengthMm, serializer);
    sse_encode_f_32(self.sensorWidthMm, serializer);
    sse_encode_f_32(self.sensorHeightMm, serializer);
    sse_encode_u_32(self.pixelWidth, serializer);
    sse_encode_u_32(self.pixelHeight, serializer);
  }

  @protected
  void sse_encode_pixel_rect(PixelRect self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_32(self.x, serializer);
    sse_encode_u_32(self.y, serializer);
    sse_encode_u_32(self.width, serializer);
    sse_encode_u_32(self.height, serializer);
  }

  @protected
  void sse_encode_pixel_size(PixelSize self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_32(self.width, serializer);
    sse_encode_u_32(self.height, serializer);
  }

  @protected
  void sse_encode_preview_exposure_match(
      PreviewExposureMatch self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.targetMeanLumaIre, serializer);
    sse_encode_f_32(self.previewRecipeOffsetEv, serializer);
    sse_encode_opt_box_autoadd_f_32(self.targetLumaStdIre, serializer);
  }

  @protected
  void sse_encode_preview_fit(PreviewFit self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_print_paper_profile(
      PrintPaperProfile self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_push_pull(PushPull self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_qr_matrix(QrMatrix self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_32(self.width, serializer);
    sse_encode_list_prim_u_8_strict(self.modules, serializer);
  }

  @protected
  void sse_encode_qr_payload_kind(
      QrPayloadKind self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_qr_scan_detection(
      QrScanDetection self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_String(self.payload, serializer);
    sse_encode_qr_payload_kind(self.kind, serializer);
    sse_encode_String(self.displayLabel, serializer);
    sse_encode_String(self.subtitle, serializer);
    sse_encode_opt_String(self.recipeJson, serializer);
    sse_encode_f_32_array_4(self.boundsNorm, serializer);
  }

  @protected
  void sse_encode_rangefinder_patch_state(
      RangefinderPatchState self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.offsetNorm, serializer);
    sse_encode_f_32(self.currentSharpness, serializer);
    sse_encode_f_32(self.peakSharpness, serializer);
    sse_encode_bool(self.aligned, serializer);
  }

  @protected
  void sse_encode_raw_metadata_info(
      RawMetadataInfo self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_String(self.make, serializer);
    sse_encode_String(self.model, serializer);
    sse_encode_u_32(self.width, serializer);
    sse_encode_u_32(self.height, serializer);
    sse_encode_String(self.cfaPattern, serializer);
    sse_encode_list_prim_f_32_strict(self.wbCoeffs, serializer);
    sse_encode_list_prim_u_16_strict(self.blackLevels, serializer);
    sse_encode_list_prim_u_16_strict(self.whiteLevels, serializer);
  }

  @protected
  void sse_encode_recipe_copy_category(
      RecipeCopyCategory self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_recipe_input_domain(
      RecipeInputDomain self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_recipe_qr_card_style(
      RecipeQrCardStyle self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_record_u_32_u_32((int, int) self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_32(self.$1, serializer);
    sse_encode_u_32(self.$2, serializer);
  }

  @protected
  void sse_encode_roll_character(RollCharacter self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_64(self.batchSeed, serializer);
    sse_encode_film_expiry(self.expiry, serializer);
    sse_encode_push_pull(self.pushPull, serializer);
    sse_encode_bool(self.authenticLeader, serializer);
  }

  @protected
  void sse_encode_sampled_photo_color(
      SampledPhotoColor self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_8(self.srgbR, serializer);
    sse_encode_u_8(self.srgbG, serializer);
    sse_encode_u_8(self.srgbB, serializer);
    sse_encode_String(self.hex, serializer);
    sse_encode_f_32(self.oklchL, serializer);
    sse_encode_f_32(self.oklchC, serializer);
    sse_encode_f_32(self.oklchHDeg, serializer);
    sse_encode_f_32(self.suggestedTemperatureK, serializer);
    sse_encode_f_32(self.suggestedTint, serializer);
  }

  @protected
  void sse_encode_sensor_exposure_capabilities(
      SensorExposureCapabilities self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_64(self.minShutterS, serializer);
    sse_encode_f_64(self.maxShutterS, serializer);
    sse_encode_u_32(self.minIso, serializer);
    sse_encode_u_32(self.maxIso, serializer);
  }

  @protected
  void sse_encode_sensor_log_mode(
      SensorLogMode self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_sensor_region(SensorRegion self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_32(self.left, serializer);
    sse_encode_u_32(self.top, serializer);
    sse_encode_u_32(self.right, serializer);
    sse_encode_u_32(self.bottom, serializer);
    sse_encode_u_32(self.centerX, serializer);
    sse_encode_u_32(self.centerY, serializer);
    sse_encode_f_32(self.normX, serializer);
    sse_encode_f_32(self.normY, serializer);
  }

  @protected
  void sse_encode_solarization_mode(
      SolarizationMode self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_spectral_custom_filter(
      SpectralCustomFilter self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_spectral_filter_shape(self.shape, serializer);
    sse_encode_f_32(self.loNm, serializer);
    sse_encode_f_32(self.hiNm, serializer);
    sse_encode_f_32(self.loRollNm, serializer);
    sse_encode_f_32(self.hiRollNm, serializer);
    sse_encode_f_32(self.floor, serializer);
    sse_encode_f_32(self.strength, serializer);
    sse_encode_bool(self.compensateExposure, serializer);
  }

  @protected
  void sse_encode_spectral_emulsion_mode(
      SpectralEmulsionMode self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_spectral_enlarger_config(
      SpectralEnlargerConfig self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.filterC, serializer);
    sse_encode_f_32(self.filterM, serializer);
    sse_encode_f_32(self.filterY, serializer);
    sse_encode_f_32(self.preflashEv, serializer);
    sse_encode_f_32(self.printExposureEv, serializer);
    sse_encode_f_32(self.developerExhaustion, serializer);
    sse_encode_negative_emulsion_profile(self.negativeProfile, serializer);
    sse_encode_print_paper_profile(self.printPaper, serializer);
    sse_encode_f_32(self.paperContrast, serializer);
    sse_encode_f_32(self.printGlare, serializer);
  }

  @protected
  void sse_encode_spectral_filter_shape(
      SpectralFilterShape self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_spectral_glass_filter(
      SpectralGlassFilter self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_spline_control_point(
      SplineControlPoint self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.x, serializer);
    sse_encode_f_32(self.y, serializer);
  }

  @protected
  void sse_encode_spot_heal_mode(SpotHealMode self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_spot_heal_offset_suggestion(
      SpotHealOffsetSuggestion self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.sourceDx, serializer);
    sse_encode_f_32(self.sourceDy, serializer);
    sse_encode_f_32(self.matchError, serializer);
  }

  @protected
  void sse_encode_spot_heal_stroke(
      SpotHealStroke self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.startX, serializer);
    sse_encode_f_32(self.startY, serializer);
    sse_encode_f_32(self.endX, serializer);
    sse_encode_f_32(self.endY, serializer);
    sse_encode_f_32(self.radius, serializer);
    sse_encode_f_32(self.feather, serializer);
    sse_encode_f_32(self.sourceDx, serializer);
    sse_encode_f_32(self.sourceDy, serializer);
    sse_encode_f_32(self.opacity, serializer);
    sse_encode_spot_heal_mode(self.mode, serializer);
  }

  @protected
  void sse_encode_stabilized_exposure_readout(
      StabilizedExposureReadout self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_32(self.displayIso, serializer);
    sse_encode_f_64(self.displayShutterS, serializer);
    sse_encode_bool(self.isoChanged, serializer);
    sse_encode_bool(self.shutterChanged, serializer);
  }
}
