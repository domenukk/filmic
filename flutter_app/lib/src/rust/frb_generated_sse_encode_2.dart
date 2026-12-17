// GENERATED PART FILE - DO NOT EDIT
// ignore_for_file: unused_import, unused_element, unnecessary_import, duplicate_ignore, invalid_use_of_internal_member, annotate_overrides, non_constant_identifier_names, curly_braces_in_flow_control_structures, prefer_const_literals_to_create_immutables, unused_field

part of 'frb_generated.dart';

abstract class RustLibApiImplSseEncode2 extends RustLibApiImplSseEncode
    implements RustLibApi {
  RustLibApiImplSseEncode2({
    required super.handler,
    required super.wire,
    required super.generalizedFrbRustBinding,
    required super.portManager,
  });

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
    sse_encode_opt_box_autoadd_film_stock_id(self.filmStock, serializer);
    sse_encode_list_prim_f_32_strict(self.colorMatrix, serializer);
    sse_encode_String(self.name, serializer);
    sse_encode_String(self.author, serializer);
    sse_encode_String(self.description, serializer);
    sse_encode_f_32(self.peakingSensitivity, serializer);
    sse_encode_focus_peaking_color(self.peakingColor, serializer);
    sse_encode_monitoring_overlays(self.overlays, serializer);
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
    sse_encode_sensor_log_mode(self.logMode, serializer);
    sse_encode_tonemap_mode(self.tonemapMode, serializer);
    sse_encode_f_32(self.blackLevel, serializer);
    sse_encode_recipe_input_domain(self.isRaw, serializer);
    sse_encode_output_color_space(self.colorSpace, serializer);
    sse_encode_f_32(self.dpcThreshold, serializer);
    sse_encode_f_32(self.gicThreshold, serializer);
    sse_encode_f_32(self.lensShadingR, serializer);
    sse_encode_f_32(self.lensShadingG, serializer);
    sse_encode_f_32(self.lensShadingB, serializer);
    sse_encode_f_32(self.localTonemapStrength, serializer);
    sse_encode_mono_contrast_filter(self.monoContrastFilter, serializer);
    sse_encode_f_32(self.flareAnamorphicStreak, serializer);
    sse_encode_anamorphic_coating(self.flareStreakTint, serializer);
    sse_encode_f_32(self.flareGhostIntensity, serializer);
    sse_encode_f_32(self.spectralDispersionAmount, serializer);
    sse_encode_aperture_blade_count(self.apertureBlades, serializer);
    sse_encode_f_32(self.lensDistortionK2, serializer);
    sse_encode_anamorphic_desqueeze(self.desqueezeRatio, serializer);
    sse_encode_framing_aspect_ratio(self.framingMask, serializer);
    sse_encode_framing_mask_opacity(self.framingMaskMode, serializer);
    sse_encode_darkroom_toner(self.darkroomToner, serializer);
    sse_encode_f_32(self.tonerIntensity, serializer);
    sse_encode_f_32(self.tonerBalance, serializer);
    sse_encode_f_32(self.hdGamma, serializer);
    sse_encode_f_32(self.hdToe, serializer);
    sse_encode_f_32(self.hdShoulder, serializer);
    sse_encode_cross_process_mode(self.crossProcessMode, serializer);
    sse_encode_solarization_mode(self.solarizationMode, serializer);
    sse_encode_f_32(self.solarizationIntensity, serializer);
    sse_encode_f_32(self.solarizationThreshold, serializer);
    sse_encode_bleach_bypass_mode(self.bleachBypassMode, serializer);
    sse_encode_f_32(self.bleachBypassIntensity, serializer);
    sse_encode_infrared_mode(self.infraredMode, serializer);
    sse_encode_f_32(self.infraredIntensity, serializer);
    sse_encode_f_32(self.hslHueRed, serializer);
    sse_encode_f_32(self.hslHueOrange, serializer);
    sse_encode_f_32(self.hslHueYellow, serializer);
    sse_encode_f_32(self.hslHueGreen, serializer);
    sse_encode_f_32(self.hslHueAqua, serializer);
    sse_encode_f_32(self.hslHueBlue, serializer);
    sse_encode_f_32(self.hslHuePurple, serializer);
    sse_encode_f_32(self.hslHueMagenta, serializer);
    sse_encode_film_format_gauge(self.filmFormatGauge, serializer);
    sse_encode_f_32(self.captureSharpening, serializer);
    sse_encode_f_32(self.dirCouplerStrength, serializer);
    sse_encode_bool(self.negativeScanInversion, serializer);
    sse_encode_f_32(self.horizonRollDeg, serializer);
    sse_encode_f_32(self.keystonePitch, serializer);
    sse_encode_f_32(self.keystoneYaw, serializer);
    sse_encode_f_32(self.defaultExposureEv, serializer);
    sse_encode_f_32(self.awbShiftKelvin, serializer);
    sse_encode_f_32(self.awbShiftTint, serializer);
    sse_encode_f_32(self.defringeAmount, serializer);
    sse_encode_f_32(self.moireSuppression, serializer);
    sse_encode_f_32(self.diffusionAmount, serializer);
    sse_encode_f_32(self.dehazeAmount, serializer);
    sse_encode_f_32(self.hdrHeadroom, serializer);
    sse_encode_lens_correction_mode(self.lensCorrection, serializer);
    sse_encode_f_32(self.stockIntensity, serializer);
    sse_encode_color_balance_three_way(self.colorBalanceThreeWay, serializer);
    sse_encode_list_targeted_color_slice(self.colorSlices, serializer);
    sse_encode_list_spot_heal_stroke(self.spotHeals, serializer);
    sse_encode_list_local_adjustment_layer(self.localLayers, serializer);
    sse_encode_optical_mist_profile(self.opticalMistProfile, serializer);
    sse_encode_f_32(self.opticalMistStrength, serializer);
    sse_encode_f_32(self.opticalMistScale, serializer);
    sse_encode_f_32(self.opticalMistWarmth, serializer);
    sse_encode_spectral_glass_filter(self.spectralGlassFilter, serializer);
    sse_encode_opt_box_autoadd_spectral_custom_filter(
        self.spectralCustomFilter, serializer);
    sse_encode_opt_box_autoadd_negative_scan_config(
        self.negativeScanConfig, serializer);
    sse_encode_dir_coupler_mode(self.dirCouplerMode, serializer);
    sse_encode_spectral_emulsion_mode(self.spectralEmulsionMode, serializer);
    sse_encode_opt_box_autoadd_spectral_enlarger_config(
        self.spectralEnlargerConfig, serializer);
    sse_encode_u_32(self.halationBounces, serializer);
    sse_encode_halation_response_mode(
        self.halationEnergyConserving, serializer);
    sse_encode_f_32(self.halationHighlightBoost, serializer);
    sse_encode_opt_box_autoadd_color_curves_config(
        self.colorCurves, serializer);
    sse_encode_gamut_warning_space(self.gamutWarningSpace, serializer);
    sse_encode_channel_isolation_mode(self.channelIsolationMode, serializer);
    sse_encode_dehaze_mode(self.dehazeMode, serializer);
    sse_encode_opt_box_autoadd_graduated_nd_recipe(
        self.graduatedNd, serializer);
    sse_encode_local_contrast_mode(self.localContrastMode, serializer);
    sse_encode_opt_box_autoadd_local_laplacian_config(
        self.localLaplacianConfig, serializer);
    sse_encode_highlight_reconstruct_config(
        self.highlightReconstruct, serializer);
    sse_encode_f_32(self.vignetteMidpoint, serializer);
    sse_encode_f_32(self.vignetteFeather, serializer);
  }

  @protected
  void sse_encode_film_sim_look(FilmSimLook self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_String(self.name, serializer);
    sse_encode_String(self.author, serializer);
    sse_encode_String(self.description, serializer);
    sse_encode_opt_box_autoadd_film_stock_id(self.filmStock, serializer);
    sse_encode_f_32(self.stockIntensity, serializer);
    sse_encode_list_prim_f_32_strict(self.colorMatrix, serializer);
    sse_encode_tonemap_mode(self.tonemapMode, serializer);
    sse_encode_f_32(self.hdrHeadroom, serializer);
    sse_encode_f_32(self.dirCouplerStrength, serializer);
    sse_encode_dir_coupler_mode(self.dirCouplerMode, serializer);
    sse_encode_spectral_emulsion_mode(self.spectralEmulsionMode, serializer);
    sse_encode_opt_box_autoadd_spectral_enlarger_config(
        self.spectralEnlargerConfig, serializer);
    sse_encode_opt_box_autoadd_spectral_custom_filter(
        self.spectralCustomFilter, serializer);
    sse_encode_f_32(self.defaultExposureEv, serializer);
    sse_encode_f_32(self.awbShiftKelvin, serializer);
    sse_encode_f_32(self.awbShiftTint, serializer);
    sse_encode_f_32(self.contrast, serializer);
    sse_encode_f_32(self.curvesMidpoint, serializer);
    sse_encode_f_32(self.hdGamma, serializer);
    sse_encode_f_32(self.hdToe, serializer);
    sse_encode_f_32(self.hdShoulder, serializer);
    sse_encode_f_32(self.curvesToeR, serializer);
    sse_encode_f_32(self.curvesToeG, serializer);
    sse_encode_f_32(self.curvesToeB, serializer);
    sse_encode_f_32(self.curvesShoulderR, serializer);
    sse_encode_f_32(self.curvesShoulderG, serializer);
    sse_encode_f_32(self.curvesShoulderB, serializer);
    sse_encode_f_32(self.saturation, serializer);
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
    sse_encode_f_32(self.hslHueRed, serializer);
    sse_encode_f_32(self.hslHueOrange, serializer);
    sse_encode_f_32(self.hslHueYellow, serializer);
    sse_encode_f_32(self.hslHueGreen, serializer);
    sse_encode_f_32(self.hslHueAqua, serializer);
    sse_encode_f_32(self.hslHueBlue, serializer);
    sse_encode_f_32(self.hslHuePurple, serializer);
    sse_encode_f_32(self.hslHueMagenta, serializer);
    sse_encode_f_32(self.splitShadowHue, serializer);
    sse_encode_f_32(self.splitShadowSaturation, serializer);
    sse_encode_f_32(self.splitHighlightHue, serializer);
    sse_encode_f_32(self.splitHighlightSaturation, serializer);
    sse_encode_f_32(self.splitBalance, serializer);
    sse_encode_color_balance_three_way(self.colorBalanceThreeWay, serializer);
    sse_encode_film_format_gauge(self.baseFilmFormatGauge, serializer);
    sse_encode_f_32(self.baseGrainAmount, serializer);
    sse_encode_f_32(self.baseGrainRoughness, serializer);
    sse_encode_f_32(self.baseGrainColorCorrelation, serializer);
    sse_encode_f_32(self.baseHalationAmount, serializer);
    sse_encode_u_32(self.baseHalationBounces, serializer);
    sse_encode_halation_response_mode(
        self.baseHalationEnergyConserving, serializer);
    sse_encode_f_32(self.baseHalationHighlightBoost, serializer);
    sse_encode_optical_mist_profile(self.baseOpticalMistProfile, serializer);
    sse_encode_f_32(self.baseOpticalMistStrength, serializer);
    sse_encode_f_32(self.baseOpticalMistScale, serializer);
    sse_encode_f_32(self.baseOpticalMistWarmth, serializer);
    sse_encode_f_32(self.baseDiffusionAmount, serializer);
    sse_encode_spectral_glass_filter(self.baseSpectralGlassFilter, serializer);
    sse_encode_mono_contrast_filter(self.baseMonoContrastFilter, serializer);
    sse_encode_infrared_mode(self.baseInfraredMode, serializer);
    sse_encode_f_32(self.baseInfraredIntensity, serializer);
    sse_encode_f_32(self.baseLightLeakIntensity, serializer);
    sse_encode_f_32(self.baseVignetteAmount, serializer);
    sse_encode_f_32(self.baseVignetteMidpoint, serializer);
    sse_encode_f_32(self.baseVignetteFeather, serializer);
    sse_encode_f_32(self.baseFlareAnamorphicStreak, serializer);
    sse_encode_anamorphic_coating(self.baseFlareStreakTint, serializer);
    sse_encode_f_32(self.baseFlareGhostIntensity, serializer);
    sse_encode_f_32(self.baseSpectralDispersionAmount, serializer);
    sse_encode_aperture_blade_count(self.baseApertureBlades, serializer);
    sse_encode_f_32(self.baseClarity, serializer);
    sse_encode_f_32(self.baseDehazeAmount, serializer);
    sse_encode_cross_process_mode(self.baseCrossProcessMode, serializer);
    sse_encode_bleach_bypass_mode(self.baseBleachBypassMode, serializer);
    sse_encode_f_32(self.baseBleachBypassIntensity, serializer);
    sse_encode_darkroom_toner(self.baseDarkroomToner, serializer);
    sse_encode_f_32(self.baseTonerIntensity, serializer);
    sse_encode_f_32(self.baseTonerBalance, serializer);
    sse_encode_solarization_mode(self.baseSolarizationMode, serializer);
    sse_encode_f_32(self.baseSolarizationIntensity, serializer);
    sse_encode_f_32(self.baseSolarizationThreshold, serializer);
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
  void sse_encode_filmic_document_format(
      FilmicDocumentFormat self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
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
  void sse_encode_focus_peaking_color(
      FocusPeakingColor self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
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
    sse_encode_list_prim_f_32_strict(self.vectorscopeBins, serializer);
    sse_encode_list_prim_f_32_strict(self.rgbParadeBins, serializer);
  }

  @protected
  void sse_encode_framing_aspect_ratio(
      FramingAspectRatio self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_framing_mask_opacity(
      FramingMaskOpacity self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_framing_spec(FramingSpec self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.cropFactor, serializer);
    sse_encode_aspect_frame(self.aspect, serializer);
  }

  @protected
  void sse_encode_frb_interactive_lod_kind(
      FrbInteractiveLodKind self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_frb_interactive_lod_mode(
      FrbInteractiveLodMode self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_frb_interactive_lod_kind(self.kind, serializer);
    sse_encode_u_32(self.scrubbingDivisor, serializer);
  }

  @protected
  void sse_encode_frb_lut_export_artifact(
      FrbLutExportArtifact self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_String(self.relativePath, serializer);
    sse_encode_list_prim_u_8_strict(self.bytes, serializer);
  }

  @protected
  void sse_encode_frb_lut_export_format(
      FrbLutExportFormat self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_frb_lut_export_qa_summary(
      FrbLutExportQaSummary self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_32(self.dimension, serializer);
    sse_encode_u_32(self.negativeJacobianCells, serializer);
    sse_encode_u_32(self.neutralReversals, serializer);
    sse_encode_f_32(self.maxSecondDiff, serializer);
    sse_encode_f_32(self.meanDeltaE00, serializer);
    sse_encode_f_32(self.p99DeltaE00, serializer);
    sse_encode_f_32(self.maxDeltaE00, serializer);
    sse_encode_bool(self.lowSplitDimensionWarning, serializer);
  }

  @protected
  void sse_encode_frb_lut_export_request(
      FrbLutExportRequest self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_film_recipe(self.recipe, serializer);
    sse_encode_opt_box_autoadd_film_stock_id(self.stockId, serializer);
    sse_encode_String(self.title, serializer);
    sse_encode_String(self.fileStem, serializer);
    sse_encode_frb_lut_export_format(self.format, serializer);
    sse_encode_lut_input_space(self.inputSpace, serializer);
    sse_encode_output_color_space(self.outputSpace, serializer);
    sse_encode_u_32(self.dimension, serializer);
    sse_encode_u_8(self.haldLevel, serializer);
    sse_encode_lut_header_profile(self.headerProfile, serializer);
    sse_encode_opt_box_autoadd_f_32(self.sdrHeadroomStops, serializer);
    sse_encode_bool(self.runQa, serializer);
  }

  @protected
  void sse_encode_frb_lut_export_result(
      FrbLutExportResult self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_list_frb_lut_export_artifact(self.artifacts, serializer);
    sse_encode_opt_box_autoadd_frb_lut_export_qa_summary(self.qa, serializer);
    sse_encode_String(self.summary, serializer);
  }

  @protected
  void sse_encode_frb_photo_edit_document(
      FrbPhotoEditDocument self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_filmic_document_format(self.format, serializer);
    sse_encode_String(self.fileExtension, serializer);
    sse_encode_u_64(self.nextModifierId, serializer);
    sse_encode_negative_develop_state(self.negative, serializer);
    sse_encode_film_sim_look(self.stock, serializer);
    sse_encode_list_frb_recipe_modifier(self.modifiers, serializer);
    sse_encode_opt_box_autoadd_color_curves_config(
        self.colorCurves, serializer);
    sse_encode_gamut_warning_space(self.gamutWarningSpace, serializer);
    sse_encode_channel_isolation_mode(self.channelIsolationMode, serializer);
    sse_encode_dehaze_mode(self.dehazeMode, serializer);
    sse_encode_opt_box_autoadd_graduated_nd_recipe(
        self.graduatedNd, serializer);
    sse_encode_local_contrast_mode(self.localContrastMode, serializer);
    sse_encode_opt_box_autoadd_local_laplacian_config(
        self.localLaplacianConfig, serializer);
  }

  @protected
  void sse_encode_frb_print_frame_visibility(
      FrbPrintFrameVisibility self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_bool(self.showFilmSimulation, serializer);
    sse_encode_bool(self.showExposureMetadata, serializer);
    sse_encode_bool(self.showCaptionLabel, serializer);
  }

  @protected
  void sse_encode_frb_recipe_modifier(
      FrbRecipeModifier self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_u_64(self.id, serializer);
    sse_encode_bool(self.enabled, serializer);
    sse_encode_f_32(self.strength, serializer);
    sse_encode_modifier_blend_mode(self.blendMode, serializer);
    sse_encode_modifier_kind(self.kind, serializer);
    sse_encode_modifier_stage_scope(self.stageScope, serializer);
    sse_encode_modifier_media_support(self.mediaSupport, serializer);
    sse_encode_bool(self.supportsStripToZero, serializer);
    sse_encode_bool(self.allowedWhileRollLocked, serializer);
    sse_encode_film_format_gauge(self.grainGauge, serializer);
    sse_encode_f_32(self.grainRoughness, serializer);
    sse_encode_f_32(self.grainColorCorrelation, serializer);
    sse_encode_u_32(self.halationBounces, serializer);
    sse_encode_halation_response_mode(self.halationResponseMode, serializer);
    sse_encode_optical_mist_profile(self.mistProfile, serializer);
    sse_encode_f_32(self.mistScale, serializer);
    sse_encode_f_32(self.mistWarmth, serializer);
    sse_encode_spectral_glass_filter(self.spectralGlassFilter, serializer);
    sse_encode_mono_contrast_filter(self.monoContrastFilter, serializer);
    sse_encode_infrared_mode(self.infraredMode, serializer);
    sse_encode_f_32(self.flareAnamorphicStreak, serializer);
    sse_encode_anamorphic_coating(self.flareStreakTint, serializer);
    sse_encode_f_32(self.flareGhostIntensity, serializer);
    sse_encode_f_32(self.flareSpectralDispersion, serializer);
    sse_encode_aperture_blade_count(self.flareApertureBlades, serializer);
    sse_encode_f_32(self.denoiseLuma, serializer);
    sse_encode_f_32(self.denoiseChroma, serializer);
    sse_encode_f_32(self.pushPullStops, serializer);
    sse_encode_cross_process_mode(self.crossProcessMode, serializer);
    sse_encode_bleach_bypass_mode(self.bleachBypassMode, serializer);
    sse_encode_darkroom_toner(self.paperToner, serializer);
    sse_encode_f_32(self.paperTonerBalance, serializer);
    sse_encode_solarization_mode(self.solarizationMode, serializer);
    sse_encode_f_32(self.solarizationThreshold, serializer);
    sse_encode_String(self.customLutTitle, serializer);
    sse_encode_opt_String(self.customLutPath, serializer);
    sse_encode_photo_frame_style(self.printFrameStyle, serializer);
    sse_encode_frb_print_frame_visibility(
        self.printFrameVisibility, serializer);
    sse_encode_String(self.printFrameCaptionLabel, serializer);
  }

  @protected
  void sse_encode_frb_saved_filter_stack_document(
      FrbSavedFilterStackDocument self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_filmic_document_format(self.format, serializer);
    sse_encode_String(self.fileExtension, serializer);
    sse_encode_String(self.name, serializer);
    sse_encode_String(self.description, serializer);
    sse_encode_list_frb_recipe_modifier(self.modifiers, serializer);
  }

  @protected
  void sse_encode_frb_video_grade_keyframe(
      FrbVideoGradeKeyframe self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.timeFraction, serializer);
    sse_encode_opt_box_autoadd_film_stock_id(self.stockId, serializer);
    sse_encode_film_recipe(self.recipe, serializer);
    sse_encode_f_32(self.cropZoom, serializer);
    sse_encode_f_32(self.panX, serializer);
    sse_encode_f_32(self.panY, serializer);
    sse_encode_keyframe_easing(self.easing, serializer);
  }

  @protected
  void sse_encode_frb_windows_camera_device(
      FrbWindowsCameraDevice self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_String(self.friendlyName, serializer);
    sse_encode_opt_String(self.alternativeName, serializer);
    sse_encode_lens_facing(self.lensFacing, serializer);
  }

  @protected
  void sse_encode_frb_windows_camera_format(
      FrbWindowsCameraFormat self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_String(self.codecOrPixelFormat, serializer);
    sse_encode_u_32(self.width, serializer);
    sse_encode_u_32(self.height, serializer);
    sse_encode_f_32(self.maxFps, serializer);
  }

  @protected
  void sse_encode_freeform_spline_curve(
      FreeformSplineCurve self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_list_spline_control_point(self.points, serializer);
  }

  @protected
  void sse_encode_gamut_warning_space(
      GamutWarningSpace self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_gps_coordinates(
      GpsCoordinates self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_64(self.latitudeDeg, serializer);
    sse_encode_f_64(self.longitudeDeg, serializer);
    sse_encode_opt_box_autoadd_f_64(self.altitudeM, serializer);
    sse_encode_opt_box_autoadd_u_64(self.timestampUtcUnixS, serializer);
  }

  @protected
  void sse_encode_gps_tagging_mode(
      GpsTaggingMode self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_graduated_nd_recipe(
      GraduatedNdRecipe self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.densityStops, serializer);
    sse_encode_f_32(self.anchorX, serializer);
    sse_encode_f_32(self.anchorY, serializer);
    sse_encode_f_32(self.angleDeg, serializer);
    sse_encode_f_32(self.softness, serializer);
    sse_encode_f_32_array_3(self.tintRgb, serializer);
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
  void sse_encode_halation_response_mode(
      HalationResponseMode self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_hardware_face_rect(
      HardwareFaceRect self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_32(self.centerXNorm, serializer);
    sse_encode_f_32(self.centerYNorm, serializer);
    sse_encode_f_32(self.widthNorm, serializer);
    sse_encode_f_32(self.heightNorm, serializer);
    sse_encode_f_32(self.confidence, serializer);
  }

  @protected
  void sse_encode_hardware_log_source(
      HardwareLogSource self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_highlight_reconstruct_config(
      HighlightReconstructConfig self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_highlight_reconstruct_mode(self.mode, serializer);
    sse_encode_f_32(self.whiteLevelScale, serializer);
    sse_encode_f_32(self.desatStrength, serializer);
    sse_encode_f_32(self.softness, serializer);
  }

  @protected
  void sse_encode_highlight_reconstruct_mode(
      HighlightReconstructMode self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_horizon_level_mode(
      HorizonLevelMode self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_horizon_level_state(
      HorizonLevelState self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_capture_orientation(self.orientation, serializer);
    sse_encode_horizon_level_mode(self.mode, serializer);
    sse_encode_f_32(self.rollDegrees, serializer);
    sse_encode_f_32(self.plumbXNorm, serializer);
    sse_encode_f_32(self.plumbYNorm, serializer);
    sse_encode_bool(self.isLevel, serializer);
  }

  @protected
  void sse_encode_i_16(int self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    serializer.buffer.putInt16(self);
  }

  @protected
  void sse_encode_i_32(int self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    serializer.buffer.putInt32(self);
  }

  @protected
  void sse_encode_i_64(PlatformInt64 self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    serializer.buffer.putPlatformInt64(self);
  }

  @protected
  void sse_encode_imu_orientation_state(
      ImuOrientationState self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_bool(self.initialized, serializer);
    sse_encode_f_64(self.rollDeg, serializer);
    sse_encode_f_64(self.pitchDeg, serializer);
    sse_encode_f_64(self.gyroMotionMagnitudeRadS, serializer);
    sse_encode_f_64(self.filteredGravityX, serializer);
    sse_encode_f_64(self.filteredGravityY, serializer);
    sse_encode_f_64(self.filteredGravityZ, serializer);
  }

  @protected
  void sse_encode_imu_sample_input(
      ImuSampleInput self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_f_64(self.accelX, serializer);
    sse_encode_f_64(self.accelY, serializer);
    sse_encode_f_64(self.accelZ, serializer);
    sse_encode_f_64(self.gyroXRadS, serializer);
    sse_encode_f_64(self.gyroYRadS, serializer);
    sse_encode_f_64(self.gyroZRadS, serializer);
    sse_encode_f_64(self.dtSeconds, serializer);
    sse_encode_f_64(self.complementaryAlpha, serializer);
  }

  @protected
  void sse_encode_infrared_mode(InfraredMode self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_keyframe_easing(
      KeyframeEasing self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
  }

  @protected
  void sse_encode_lens_correction_mode(
      LensCorrectionMode self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.index, serializer);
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
  void sse_encode_list_camera_lens_routing_candidate(
      List<CameraLensRoutingCandidate> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    for (final item in self) {
      sse_encode_camera_lens_routing_candidate(item, serializer);
    }
  }

  @protected
  void sse_encode_list_film_recipe(
      List<FilmRecipe> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    for (final item in self) {
      sse_encode_film_recipe(item, serializer);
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
  void sse_encode_list_frb_lut_export_artifact(
      List<FrbLutExportArtifact> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    for (final item in self) {
      sse_encode_frb_lut_export_artifact(item, serializer);
    }
  }

  @protected
  void sse_encode_list_frb_recipe_modifier(
      List<FrbRecipeModifier> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    for (final item in self) {
      sse_encode_frb_recipe_modifier(item, serializer);
    }
  }

  @protected
  void sse_encode_list_frb_video_grade_keyframe(
      List<FrbVideoGradeKeyframe> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    for (final item in self) {
      sse_encode_frb_video_grade_keyframe(item, serializer);
    }
  }

  @protected
  void sse_encode_list_frb_windows_camera_device(
      List<FrbWindowsCameraDevice> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    for (final item in self) {
      sse_encode_frb_windows_camera_device(item, serializer);
    }
  }

  @protected
  void sse_encode_list_frb_windows_camera_format(
      List<FrbWindowsCameraFormat> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    for (final item in self) {
      sse_encode_frb_windows_camera_format(item, serializer);
    }
  }

  @protected
  void sse_encode_list_hardware_face_rect(
      List<HardwareFaceRect> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    for (final item in self) {
      sse_encode_hardware_face_rect(item, serializer);
    }
  }

  @protected
  void sse_encode_list_lens_route(
      List<LensRoute> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    for (final item in self) {
      sse_encode_lens_route(item, serializer);
    }
  }

  @protected
  void sse_encode_list_list_prim_u_16_strict(
      List<Uint16List> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    for (final item in self) {
      sse_encode_list_prim_u_16_strict(item, serializer);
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
  void sse_encode_list_local_adjustment_layer(
      List<LocalAdjustmentLayer> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    for (final item in self) {
      sse_encode_local_adjustment_layer(item, serializer);
    }
  }

  @protected
  void sse_encode_list_magic_mask_seed(
      List<MagicMaskSeed> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    for (final item in self) {
      sse_encode_magic_mask_seed(item, serializer);
    }
  }

  @protected
  void sse_encode_list_modifier_kind(
      List<ModifierKind> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    for (final item in self) {
      sse_encode_modifier_kind(item, serializer);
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
  void sse_encode_list_prim_f_32_loose(
      List<double> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    serializer.buffer.putFloat32List(
        self is Float32List ? self : Float32List.fromList(self));
  }

  @protected
  void sse_encode_list_prim_f_32_strict(
      Float32List self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    serializer.buffer.putFloat32List(self);
  }

  @protected
  void sse_encode_list_prim_u_16_loose(
      List<int> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    serializer.buffer
        .putUint16List(self is Uint16List ? self : Uint16List.fromList(self));
  }

  @protected
  void sse_encode_list_prim_u_16_strict(
      Uint16List self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    serializer.buffer.putUint16List(self);
  }

  @protected
  void sse_encode_list_prim_u_32_loose(
      List<int> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    serializer.buffer
        .putUint32List(self is Uint32List ? self : Uint32List.fromList(self));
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
  void sse_encode_list_recipe_copy_category(
      List<RecipeCopyCategory> self, SseSerializer serializer) {
    // Codec=Sse (Serialization based), see doc to use other codecs
    sse_encode_i_32(self.length, serializer);
    for (final item in self) {
      sse_encode_recipe_copy_category(item, serializer);
    }
  }
}
