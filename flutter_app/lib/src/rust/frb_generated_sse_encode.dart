// GENERATED PART FILE - DO NOT EDIT
// ignore_for_file: unused_import, unused_element, unnecessary_import, duplicate_ignore, invalid_use_of_internal_member, annotate_overrides, non_constant_identifier_names, curly_braces_in_flow_control_structures, prefer_const_literals_to_create_immutables, unused_field

part of 'frb_generated.dart';

abstract class RustLibApiImplSseEncode extends RustLibApiImplSse2 {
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
  void sse_encode_aspect_frame(AspectFrame self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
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
  void sse_encode_bool(bool self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    serializer.buffer.putUint8(self ? 1 : 0);
  }

  @protected
  void sse_encode_box_autoadd_capture_finishing(
      CaptureFinishing self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_capture_finishing(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_developed_frame_manifest(
      DevelopedFrameManifest self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_developed_frame_manifest(self, serializer);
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
  void sse_encode_box_autoadd_gravity_vector(
      GravityVector self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_gravity_vector(self, serializer);
  }

  @protected
  void sse_encode_box_autoadd_lens_route(
      LensRoute self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_lens_route(self, serializer);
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
  void sse_encode_f_32(double self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    serializer.buffer.putFloat32(self);
  }

  @protected
  void sse_encode_film_expiry(FilmExpiry self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_film_recipe(FilmRecipe self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_bool(self.smartAwb, serializer);
    sse_encode_f_32(self.temperature, serializer);
    sse_encode_f_32(self.tint, serializer);
    sse_encode_bool(self.smartExposure, serializer);
    sse_encode_f_32(self.shadowLift, serializer);
    sse_encode_f_32(self.highlightRolloff, serializer);
    sse_encode_f_32(self.saturation, serializer);
    sse_encode_f_32(self.contrast, serializer);
    sse_encode_f_32(self.clarity, serializer);
    sse_encode_f_32(self.sharpening, serializer);
    sse_encode_f_32(self.denoiseChroma, serializer);
    sse_encode_f_32(self.denoiseLuma, serializer);
    sse_encode_f_32(self.facePriorityWeight, serializer);
    sse_encode_f_32(self.vignetteAmount, serializer);
    sse_encode_f_32(self.hdrIntensity, serializer);
    sse_encode_f_32(self.curvesMidpoint, serializer);
    sse_encode_f_32(self.lightLeakIntensity, serializer);
    sse_encode_f_32(self.halationAmount, serializer);
    sse_encode_f_32(self.grainAmount, serializer);
    sse_encode_f_32(self.grainRoughness, serializer);
    sse_encode_f_32(self.grainColorCorrelation, serializer);
    sse_encode_f_32(self.chromaticAberrationAmount, serializer);
    sse_encode_f_32(self.lensDistortionAmount, serializer);
    sse_encode_u_32(self.iso, serializer);
    sse_encode_u_64(self.exposureTimeNs, serializer);
    sse_encode_f_32(self.exposureCompensation, serializer);
    sse_encode_String(self.filmStock, serializer);
    sse_encode_list_prim_f_32_strict(self.colorMatrix, serializer);
    sse_encode_String(self.name, serializer);
    sse_encode_String(self.author, serializer);
    sse_encode_String(self.description, serializer);
    sse_encode_f_32(self.peakingSensitivity, serializer);
    sse_encode_i_32(self.peakingColor, serializer);
    sse_encode_bool(self.zebraStripesEnabled, serializer);
    sse_encode_bool(self.falseColorEnabled, serializer);
    sse_encode_bool(self.waveformEnabled, serializer);
    sse_encode_f_32(self.curvesToeR, serializer);
    sse_encode_f_32(self.curvesToeG, serializer);
    sse_encode_f_32(self.curvesToeB, serializer);
    sse_encode_f_32(self.curvesShoulderR, serializer);
    sse_encode_f_32(self.curvesShoulderG, serializer);
    sse_encode_f_32(self.curvesShoulderB, serializer);
    sse_encode_f_32(self.hslSatReds, serializer);
    sse_encode_f_32(self.hslSatOranges, serializer);
    sse_encode_f_32(self.hslSatYellows, serializer);
    sse_encode_f_32(self.hslSatGreens, serializer);
    sse_encode_f_32(self.hslSatCyans, serializer);
    sse_encode_f_32(self.hslSatBlues, serializer);
    sse_encode_f_32(self.hslSatPurples, serializer);
    sse_encode_f_32(self.hslSatMagentas, serializer);
    sse_encode_f_32(self.hslLumReds, serializer);
    sse_encode_f_32(self.hslLumOranges, serializer);
    sse_encode_f_32(self.hslLumYellows, serializer);
    sse_encode_f_32(self.hslLumGreens, serializer);
    sse_encode_f_32(self.hslLumCyans, serializer);
    sse_encode_f_32(self.hslLumBlues, serializer);
    sse_encode_f_32(self.hslLumPurples, serializer);
    sse_encode_f_32(self.hslLumMagentas, serializer);
    sse_encode_f_32(self.splitShadowHue, serializer);
    sse_encode_f_32(self.splitShadowSaturation, serializer);
    sse_encode_f_32(self.splitHighlightHue, serializer);
    sse_encode_f_32(self.splitHighlightSaturation, serializer);
    sse_encode_f_32(self.splitBalance, serializer);
    sse_encode_f_32(self.time, serializer);
    sse_encode_i_32(self.logMode, serializer);
    sse_encode_i_32(self.tonemapMode, serializer);
    sse_encode_f_32(self.blackLevel, serializer);
    sse_encode_i_32(self.isRaw, serializer);
    sse_encode_String(self.colorSpace, serializer);
    sse_encode_f_32(self.dpcThreshold, serializer);
    sse_encode_f_32(self.gicThreshold, serializer);
    sse_encode_f_32(self.lensShadingR, serializer);
    sse_encode_f_32(self.lensShadingG, serializer);
    sse_encode_f_32(self.lensShadingB, serializer);
    sse_encode_f_32(self.localTonemapStrength, serializer);
    sse_encode_mono_contrast_filter(self.monoContrastFilter, serializer);
  }

  @protected
  void sse_encode_film_stock_category(
      FilmStockCategory self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_film_stock_id(FilmStockId self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_film_stock_preset(
      FilmStockPreset self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_film_stock_id(self.id, serializer);
    sse_encode_String(self.slug, serializer);
    sse_encode_String(self.name, serializer);
    sse_encode_String(self.code, serializer);
    sse_encode_String(self.tagline, serializer);
    sse_encode_film_stock_category(self.category, serializer);
    sse_encode_u_32(self.isoNative, serializer);
    sse_encode_String(self.characteristicSummary, serializer);
    sse_encode_u_32(self.accentHex, serializer);
    sse_encode_opt_String(self.lutAssetName, serializer);
    sse_encode_film_recipe(self.recipe, serializer);
  }

  @protected
  void sse_encode_finishing_plan(FinishingPlan self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_pixel_size(self.storedSize, serializer);
    sse_encode_pixel_rect(self.displayCrop, serializer);
    sse_encode_pixel_rect(self.sensorCrop, serializer);
    sse_encode_tiff_orientation(self.orientation, serializer);
    sse_encode_pixel_size(self.outputSize, serializer);
    sse_encode_pixel_size(self.previewSize, serializer);
  }

  @protected
  void sse_encode_frame_scopes(FrameScopes self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_list_prim_u_32_strict(self.lumaHistogram, serializer);
    sse_encode_list_prim_u_32_strict(self.redHistogram, serializer);
    sse_encode_list_prim_u_32_strict(self.greenHistogram, serializer);
    sse_encode_list_prim_u_32_strict(self.blueHistogram, serializer);
    sse_encode_list_waveform_column(self.waveformColumns, serializer);
    sse_encode_f_32(self.shadowClippingRatio, serializer);
    sse_encode_f_32(self.highlightClippingRatio, serializer);
    sse_encode_f_32(self.meanLumaIre, serializer);
    sse_encode_f_32(self.dynamicRangeStops, serializer);
    sse_encode_f_32(self.focusSharpnessScore, serializer);
    sse_encode_f_32(self.estimatedTemperatureK, serializer);
    sse_encode_f_32(self.estimatedTint, serializer);
  }

  @protected
  void sse_encode_framing_spec(FramingSpec self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.cropFactor, serializer);
    sse_encode_aspect_frame(self.aspect, serializer);
  }

  @protected
  void sse_encode_gravity_source(GravitySource self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_gravity_vector(GravityVector self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.x, serializer);
    sse_encode_f_32(self.y, serializer);
    sse_encode_f_32(self.z, serializer);
    sse_encode_gravity_source(self.source, serializer);
  }

  @protected
  void sse_encode_hardware_log_source(
      HardwareLogSource self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_i_32(int self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    serializer.buffer.putInt32(self);
  }

  @protected
  void sse_encode_lens_facing(LensFacing self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_lens_route(LensRoute self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_String(self.physicalCameraId, serializer);
    sse_encode_f_32(self.cropFactor, serializer);
    sse_encode_f_32(self.equivalentFocalMm, serializer);
    sse_encode_f_32(self.effectiveMegapixels, serializer);
  }

  @protected
  void sse_encode_list_String(List<String> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    for (final item in self) {
      sse_encode_String(item, serializer);
    }
  }

  @protected
  void sse_encode_list_film_stock_preset(
      List<FilmStockPreset> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    for (final item in self) {
      sse_encode_film_stock_preset(item, serializer);
    }
  }

  @protected
  void sse_encode_list_list_prim_u_8_strict(
      List<Uint8List> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    for (final item in self) {
      sse_encode_list_prim_u_8_strict(item, serializer);
    }
  }

  @protected
  void sse_encode_list_physical_camera(
      List<PhysicalCamera> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    for (final item in self) {
      sse_encode_physical_camera(item, serializer);
    }
  }

  @protected
  void sse_encode_list_prim_f_32_strict(
      Float32List self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    serializer.buffer.putFloat32List(self);
  }

  @protected
  void sse_encode_list_prim_u_16_strict(
      Uint16List self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    serializer.buffer.putUint16List(self);
  }

  @protected
  void sse_encode_list_prim_u_32_strict(
      Uint32List self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    serializer.buffer.putUint32List(self);
  }

  @protected
  void sse_encode_list_prim_u_8_loose(
      List<int> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    serializer.buffer
        .putUint8List(self is Uint8List ? self : Uint8List.fromList(self));
  }

  @protected
  void sse_encode_list_prim_u_8_strict(
      Uint8List self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    serializer.buffer.putUint8List(self);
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
  void sse_encode_mono_contrast_filter(
      MonoContrastFilter self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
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
  void sse_encode_opt_box_autoadd_film_stock_id(
      FilmStockId? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_box_autoadd_film_stock_id(self, serializer);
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
  void sse_encode_opt_box_autoadd_raw_metadata_info(
      RawMetadataInfo? self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs

    sse_encode_bool(self != null, serializer);
    if (self != null) {
      sse_encode_box_autoadd_raw_metadata_info(self, serializer);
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
  void sse_encode_output_resolution(
      OutputResolution self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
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
  void sse_encode_preview_fit(PreviewFit self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_push_pull(PushPull self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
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
  void sse_encode_roll_character(RollCharacter self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_64(self.batchSeed, serializer);
    sse_encode_film_expiry(self.expiry, serializer);
    sse_encode_push_pull(self.pushPull, serializer);
    sse_encode_bool(self.authenticLeader, serializer);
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
  void sse_encode_synthetic_scene_preset(
      SyntheticScenePreset self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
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
}
