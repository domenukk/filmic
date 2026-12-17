// GENERATED PART FILE - DO NOT EDIT
// ignore_for_file: unused_import, unused_element, unnecessary_import, duplicate_ignore, invalid_use_of_internal_member, annotate_overrides, non_constant_identifier_names, curly_braces_in_flow_control_structures, prefer_const_literals_to_create_immutables, unused_field

part of 'frb_generated.dart';

abstract class RustLibApiImplDco2 extends RustLibApiImplDco
    implements RustLibApi {
  RustLibApiImplDco2({
    required super.handler,
    required super.wire,
    required super.generalizedFrbRustBinding,
    required super.portManager,
  });

  @protected
  FilmRecipe dco_decode_film_recipe(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 149)
      throw Exception(
          'unexpected arr length: expect 149 but see ${arr.length}');
    return FilmRecipe(
      smartAwb: dco_decode_bool(arr[0]),
      temperature: dco_decode_f_32(arr[1]),
      tint: dco_decode_f_32(arr[2]),
      smartExposure: dco_decode_bool(arr[3]),
      shadowLift: dco_decode_f_32(arr[4]),
      highlightRolloff: dco_decode_f_32(arr[5]),
      saturation: dco_decode_f_32(arr[6]),
      contrast: dco_decode_f_32(arr[7]),
      clarity: dco_decode_f_32(arr[8]),
      sharpening: dco_decode_f_32(arr[9]),
      denoiseChroma: dco_decode_f_32(arr[10]),
      denoiseLuma: dco_decode_f_32(arr[11]),
      facePriorityWeight: dco_decode_f_32(arr[12]),
      vignetteAmount: dco_decode_f_32(arr[13]),
      hdrIntensity: dco_decode_f_32(arr[14]),
      curvesMidpoint: dco_decode_f_32(arr[15]),
      lightLeakIntensity: dco_decode_f_32(arr[16]),
      halationAmount: dco_decode_f_32(arr[17]),
      grainAmount: dco_decode_f_32(arr[18]),
      grainRoughness: dco_decode_f_32(arr[19]),
      grainColorCorrelation: dco_decode_f_32(arr[20]),
      chromaticAberrationAmount: dco_decode_f_32(arr[21]),
      lensDistortionAmount: dco_decode_f_32(arr[22]),
      iso: dco_decode_u_32(arr[23]),
      exposureTimeNs: dco_decode_u_64(arr[24]),
      exposureCompensation: dco_decode_f_32(arr[25]),
      filmStock: dco_decode_opt_box_autoadd_film_stock_id(arr[26]),
      colorMatrix: dco_decode_list_prim_f_32_strict(arr[27]),
      name: dco_decode_String(arr[28]),
      author: dco_decode_String(arr[29]),
      description: dco_decode_String(arr[30]),
      peakingSensitivity: dco_decode_f_32(arr[31]),
      peakingColor: dco_decode_focus_peaking_color(arr[32]),
      overlays: dco_decode_monitoring_overlays(arr[33]),
      curvesToeR: dco_decode_f_32(arr[34]),
      curvesToeG: dco_decode_f_32(arr[35]),
      curvesToeB: dco_decode_f_32(arr[36]),
      curvesShoulderR: dco_decode_f_32(arr[37]),
      curvesShoulderG: dco_decode_f_32(arr[38]),
      curvesShoulderB: dco_decode_f_32(arr[39]),
      hslSatReds: dco_decode_f_32(arr[40]),
      hslSatOranges: dco_decode_f_32(arr[41]),
      hslSatYellows: dco_decode_f_32(arr[42]),
      hslSatGreens: dco_decode_f_32(arr[43]),
      hslSatCyans: dco_decode_f_32(arr[44]),
      hslSatBlues: dco_decode_f_32(arr[45]),
      hslSatPurples: dco_decode_f_32(arr[46]),
      hslSatMagentas: dco_decode_f_32(arr[47]),
      hslLumReds: dco_decode_f_32(arr[48]),
      hslLumOranges: dco_decode_f_32(arr[49]),
      hslLumYellows: dco_decode_f_32(arr[50]),
      hslLumGreens: dco_decode_f_32(arr[51]),
      hslLumCyans: dco_decode_f_32(arr[52]),
      hslLumBlues: dco_decode_f_32(arr[53]),
      hslLumPurples: dco_decode_f_32(arr[54]),
      hslLumMagentas: dco_decode_f_32(arr[55]),
      splitShadowHue: dco_decode_f_32(arr[56]),
      splitShadowSaturation: dco_decode_f_32(arr[57]),
      splitHighlightHue: dco_decode_f_32(arr[58]),
      splitHighlightSaturation: dco_decode_f_32(arr[59]),
      splitBalance: dco_decode_f_32(arr[60]),
      time: dco_decode_f_32(arr[61]),
      logMode: dco_decode_sensor_log_mode(arr[62]),
      tonemapMode: dco_decode_tonemap_mode(arr[63]),
      blackLevel: dco_decode_f_32(arr[64]),
      isRaw: dco_decode_recipe_input_domain(arr[65]),
      colorSpace: dco_decode_output_color_space(arr[66]),
      dpcThreshold: dco_decode_f_32(arr[67]),
      gicThreshold: dco_decode_f_32(arr[68]),
      lensShadingR: dco_decode_f_32(arr[69]),
      lensShadingG: dco_decode_f_32(arr[70]),
      lensShadingB: dco_decode_f_32(arr[71]),
      localTonemapStrength: dco_decode_f_32(arr[72]),
      monoContrastFilter: dco_decode_mono_contrast_filter(arr[73]),
      flareAnamorphicStreak: dco_decode_f_32(arr[74]),
      flareStreakTint: dco_decode_anamorphic_coating(arr[75]),
      flareGhostIntensity: dco_decode_f_32(arr[76]),
      spectralDispersionAmount: dco_decode_f_32(arr[77]),
      apertureBlades: dco_decode_aperture_blade_count(arr[78]),
      lensDistortionK2: dco_decode_f_32(arr[79]),
      desqueezeRatio: dco_decode_anamorphic_desqueeze(arr[80]),
      framingMask: dco_decode_framing_aspect_ratio(arr[81]),
      framingMaskMode: dco_decode_framing_mask_opacity(arr[82]),
      darkroomToner: dco_decode_darkroom_toner(arr[83]),
      tonerIntensity: dco_decode_f_32(arr[84]),
      tonerBalance: dco_decode_f_32(arr[85]),
      hdGamma: dco_decode_f_32(arr[86]),
      hdToe: dco_decode_f_32(arr[87]),
      hdShoulder: dco_decode_f_32(arr[88]),
      crossProcessMode: dco_decode_cross_process_mode(arr[89]),
      solarizationMode: dco_decode_solarization_mode(arr[90]),
      solarizationIntensity: dco_decode_f_32(arr[91]),
      solarizationThreshold: dco_decode_f_32(arr[92]),
      bleachBypassMode: dco_decode_bleach_bypass_mode(arr[93]),
      bleachBypassIntensity: dco_decode_f_32(arr[94]),
      infraredMode: dco_decode_infrared_mode(arr[95]),
      infraredIntensity: dco_decode_f_32(arr[96]),
      hslHueRed: dco_decode_f_32(arr[97]),
      hslHueOrange: dco_decode_f_32(arr[98]),
      hslHueYellow: dco_decode_f_32(arr[99]),
      hslHueGreen: dco_decode_f_32(arr[100]),
      hslHueAqua: dco_decode_f_32(arr[101]),
      hslHueBlue: dco_decode_f_32(arr[102]),
      hslHuePurple: dco_decode_f_32(arr[103]),
      hslHueMagenta: dco_decode_f_32(arr[104]),
      filmFormatGauge: dco_decode_film_format_gauge(arr[105]),
      captureSharpening: dco_decode_f_32(arr[106]),
      dirCouplerStrength: dco_decode_f_32(arr[107]),
      negativeScanInversion: dco_decode_bool(arr[108]),
      horizonRollDeg: dco_decode_f_32(arr[109]),
      keystonePitch: dco_decode_f_32(arr[110]),
      keystoneYaw: dco_decode_f_32(arr[111]),
      defaultExposureEv: dco_decode_f_32(arr[112]),
      awbShiftKelvin: dco_decode_f_32(arr[113]),
      awbShiftTint: dco_decode_f_32(arr[114]),
      defringeAmount: dco_decode_f_32(arr[115]),
      moireSuppression: dco_decode_f_32(arr[116]),
      diffusionAmount: dco_decode_f_32(arr[117]),
      dehazeAmount: dco_decode_f_32(arr[118]),
      hdrHeadroom: dco_decode_f_32(arr[119]),
      lensCorrection: dco_decode_lens_correction_mode(arr[120]),
      stockIntensity: dco_decode_f_32(arr[121]),
      colorBalanceThreeWay: dco_decode_color_balance_three_way(arr[122]),
      colorSlices: dco_decode_list_targeted_color_slice(arr[123]),
      spotHeals: dco_decode_list_spot_heal_stroke(arr[124]),
      localLayers: dco_decode_list_local_adjustment_layer(arr[125]),
      opticalMistProfile: dco_decode_optical_mist_profile(arr[126]),
      opticalMistStrength: dco_decode_f_32(arr[127]),
      opticalMistScale: dco_decode_f_32(arr[128]),
      opticalMistWarmth: dco_decode_f_32(arr[129]),
      spectralGlassFilter: dco_decode_spectral_glass_filter(arr[130]),
      spectralCustomFilter:
          dco_decode_opt_box_autoadd_spectral_custom_filter(arr[131]),
      negativeScanConfig:
          dco_decode_opt_box_autoadd_negative_scan_config(arr[132]),
      dirCouplerMode: dco_decode_dir_coupler_mode(arr[133]),
      spectralEmulsionMode: dco_decode_spectral_emulsion_mode(arr[134]),
      spectralEnlargerConfig:
          dco_decode_opt_box_autoadd_spectral_enlarger_config(arr[135]),
      halationBounces: dco_decode_u_32(arr[136]),
      halationEnergyConserving: dco_decode_halation_response_mode(arr[137]),
      halationHighlightBoost: dco_decode_f_32(arr[138]),
      colorCurves: dco_decode_opt_box_autoadd_color_curves_config(arr[139]),
      gamutWarningSpace: dco_decode_gamut_warning_space(arr[140]),
      channelIsolationMode: dco_decode_channel_isolation_mode(arr[141]),
      dehazeMode: dco_decode_dehaze_mode(arr[142]),
      graduatedNd: dco_decode_opt_box_autoadd_graduated_nd_recipe(arr[143]),
      localContrastMode: dco_decode_local_contrast_mode(arr[144]),
      localLaplacianConfig:
          dco_decode_opt_box_autoadd_local_laplacian_config(arr[145]),
      highlightReconstruct: dco_decode_highlight_reconstruct_config(arr[146]),
      vignetteMidpoint: dco_decode_f_32(arr[147]),
      vignetteFeather: dco_decode_f_32(arr[148]),
    );
  }

  @protected
  FilmSimLook dco_decode_film_sim_look(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 95)
      throw Exception('unexpected arr length: expect 95 but see ${arr.length}');
    return FilmSimLook(
      name: dco_decode_String(arr[0]),
      author: dco_decode_String(arr[1]),
      description: dco_decode_String(arr[2]),
      filmStock: dco_decode_opt_box_autoadd_film_stock_id(arr[3]),
      stockIntensity: dco_decode_f_32(arr[4]),
      colorMatrix: dco_decode_list_prim_f_32_strict(arr[5]),
      tonemapMode: dco_decode_tonemap_mode(arr[6]),
      hdrHeadroom: dco_decode_f_32(arr[7]),
      dirCouplerStrength: dco_decode_f_32(arr[8]),
      dirCouplerMode: dco_decode_dir_coupler_mode(arr[9]),
      spectralEmulsionMode: dco_decode_spectral_emulsion_mode(arr[10]),
      spectralEnlargerConfig:
          dco_decode_opt_box_autoadd_spectral_enlarger_config(arr[11]),
      spectralCustomFilter:
          dco_decode_opt_box_autoadd_spectral_custom_filter(arr[12]),
      defaultExposureEv: dco_decode_f_32(arr[13]),
      awbShiftKelvin: dco_decode_f_32(arr[14]),
      awbShiftTint: dco_decode_f_32(arr[15]),
      contrast: dco_decode_f_32(arr[16]),
      curvesMidpoint: dco_decode_f_32(arr[17]),
      hdGamma: dco_decode_f_32(arr[18]),
      hdToe: dco_decode_f_32(arr[19]),
      hdShoulder: dco_decode_f_32(arr[20]),
      curvesToeR: dco_decode_f_32(arr[21]),
      curvesToeG: dco_decode_f_32(arr[22]),
      curvesToeB: dco_decode_f_32(arr[23]),
      curvesShoulderR: dco_decode_f_32(arr[24]),
      curvesShoulderG: dco_decode_f_32(arr[25]),
      curvesShoulderB: dco_decode_f_32(arr[26]),
      saturation: dco_decode_f_32(arr[27]),
      hslSatReds: dco_decode_f_32(arr[28]),
      hslSatOranges: dco_decode_f_32(arr[29]),
      hslSatYellows: dco_decode_f_32(arr[30]),
      hslSatGreens: dco_decode_f_32(arr[31]),
      hslSatCyans: dco_decode_f_32(arr[32]),
      hslSatBlues: dco_decode_f_32(arr[33]),
      hslSatPurples: dco_decode_f_32(arr[34]),
      hslSatMagentas: dco_decode_f_32(arr[35]),
      hslLumReds: dco_decode_f_32(arr[36]),
      hslLumOranges: dco_decode_f_32(arr[37]),
      hslLumYellows: dco_decode_f_32(arr[38]),
      hslLumGreens: dco_decode_f_32(arr[39]),
      hslLumCyans: dco_decode_f_32(arr[40]),
      hslLumBlues: dco_decode_f_32(arr[41]),
      hslLumPurples: dco_decode_f_32(arr[42]),
      hslLumMagentas: dco_decode_f_32(arr[43]),
      hslHueRed: dco_decode_f_32(arr[44]),
      hslHueOrange: dco_decode_f_32(arr[45]),
      hslHueYellow: dco_decode_f_32(arr[46]),
      hslHueGreen: dco_decode_f_32(arr[47]),
      hslHueAqua: dco_decode_f_32(arr[48]),
      hslHueBlue: dco_decode_f_32(arr[49]),
      hslHuePurple: dco_decode_f_32(arr[50]),
      hslHueMagenta: dco_decode_f_32(arr[51]),
      splitShadowHue: dco_decode_f_32(arr[52]),
      splitShadowSaturation: dco_decode_f_32(arr[53]),
      splitHighlightHue: dco_decode_f_32(arr[54]),
      splitHighlightSaturation: dco_decode_f_32(arr[55]),
      splitBalance: dco_decode_f_32(arr[56]),
      colorBalanceThreeWay: dco_decode_color_balance_three_way(arr[57]),
      baseFilmFormatGauge: dco_decode_film_format_gauge(arr[58]),
      baseGrainAmount: dco_decode_f_32(arr[59]),
      baseGrainRoughness: dco_decode_f_32(arr[60]),
      baseGrainColorCorrelation: dco_decode_f_32(arr[61]),
      baseHalationAmount: dco_decode_f_32(arr[62]),
      baseHalationBounces: dco_decode_u_32(arr[63]),
      baseHalationEnergyConserving: dco_decode_halation_response_mode(arr[64]),
      baseHalationHighlightBoost: dco_decode_f_32(arr[65]),
      baseOpticalMistProfile: dco_decode_optical_mist_profile(arr[66]),
      baseOpticalMistStrength: dco_decode_f_32(arr[67]),
      baseOpticalMistScale: dco_decode_f_32(arr[68]),
      baseOpticalMistWarmth: dco_decode_f_32(arr[69]),
      baseDiffusionAmount: dco_decode_f_32(arr[70]),
      baseSpectralGlassFilter: dco_decode_spectral_glass_filter(arr[71]),
      baseMonoContrastFilter: dco_decode_mono_contrast_filter(arr[72]),
      baseInfraredMode: dco_decode_infrared_mode(arr[73]),
      baseInfraredIntensity: dco_decode_f_32(arr[74]),
      baseLightLeakIntensity: dco_decode_f_32(arr[75]),
      baseVignetteAmount: dco_decode_f_32(arr[76]),
      baseVignetteMidpoint: dco_decode_f_32(arr[77]),
      baseVignetteFeather: dco_decode_f_32(arr[78]),
      baseFlareAnamorphicStreak: dco_decode_f_32(arr[79]),
      baseFlareStreakTint: dco_decode_anamorphic_coating(arr[80]),
      baseFlareGhostIntensity: dco_decode_f_32(arr[81]),
      baseSpectralDispersionAmount: dco_decode_f_32(arr[82]),
      baseApertureBlades: dco_decode_aperture_blade_count(arr[83]),
      baseClarity: dco_decode_f_32(arr[84]),
      baseDehazeAmount: dco_decode_f_32(arr[85]),
      baseCrossProcessMode: dco_decode_cross_process_mode(arr[86]),
      baseBleachBypassMode: dco_decode_bleach_bypass_mode(arr[87]),
      baseBleachBypassIntensity: dco_decode_f_32(arr[88]),
      baseDarkroomToner: dco_decode_darkroom_toner(arr[89]),
      baseTonerIntensity: dco_decode_f_32(arr[90]),
      baseTonerBalance: dco_decode_f_32(arr[91]),
      baseSolarizationMode: dco_decode_solarization_mode(arr[92]),
      baseSolarizationIntensity: dco_decode_f_32(arr[93]),
      baseSolarizationThreshold: dco_decode_f_32(arr[94]),
    );
  }

  @protected
  FilmStockCategory dco_decode_film_stock_category(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return FilmStockCategory.values[raw as int];
  }

  @protected
  FilmStockId dco_decode_film_stock_id(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return FilmStockId.values[raw as int];
  }

  @protected
  FilmStockPreset dco_decode_film_stock_preset(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 11)
      throw Exception('unexpected arr length: expect 11 but see ${arr.length}');
    return FilmStockPreset(
      id: dco_decode_film_stock_id(arr[0]),
      slug: dco_decode_String(arr[1]),
      name: dco_decode_String(arr[2]),
      code: dco_decode_String(arr[3]),
      tagline: dco_decode_String(arr[4]),
      category: dco_decode_film_stock_category(arr[5]),
      isoNative: dco_decode_u_32(arr[6]),
      characteristicSummary: dco_decode_String(arr[7]),
      accentHex: dco_decode_u_32(arr[8]),
      lutAssetName: dco_decode_opt_String(arr[9]),
      recipe: dco_decode_film_recipe(arr[10]),
    );
  }

  @protected
  FilmicDocumentFormat dco_decode_filmic_document_format(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return FilmicDocumentFormat.values[raw as int];
  }

  @protected
  FinishingPlan dco_decode_finishing_plan(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 6)
      throw Exception('unexpected arr length: expect 6 but see ${arr.length}');
    return FinishingPlan(
      storedSize: dco_decode_pixel_size(arr[0]),
      displayCrop: dco_decode_pixel_rect(arr[1]),
      sensorCrop: dco_decode_pixel_rect(arr[2]),
      orientation: dco_decode_tiff_orientation(arr[3]),
      outputSize: dco_decode_pixel_size(arr[4]),
      previewSize: dco_decode_pixel_size(arr[5]),
    );
  }

  @protected
  FocusPeakingColor dco_decode_focus_peaking_color(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return FocusPeakingColor.values[raw as int];
  }

  @protected
  FrameScopes dco_decode_frame_scopes(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 14)
      throw Exception('unexpected arr length: expect 14 but see ${arr.length}');
    return FrameScopes(
      lumaHistogram: dco_decode_list_prim_u_32_strict(arr[0]),
      redHistogram: dco_decode_list_prim_u_32_strict(arr[1]),
      greenHistogram: dco_decode_list_prim_u_32_strict(arr[2]),
      blueHistogram: dco_decode_list_prim_u_32_strict(arr[3]),
      waveformColumns: dco_decode_list_waveform_column(arr[4]),
      shadowClippingRatio: dco_decode_f_32(arr[5]),
      highlightClippingRatio: dco_decode_f_32(arr[6]),
      meanLumaIre: dco_decode_f_32(arr[7]),
      dynamicRangeStops: dco_decode_f_32(arr[8]),
      focusSharpnessScore: dco_decode_f_32(arr[9]),
      estimatedTemperatureK: dco_decode_f_32(arr[10]),
      estimatedTint: dco_decode_f_32(arr[11]),
      vectorscopeBins: dco_decode_list_prim_f_32_strict(arr[12]),
      rgbParadeBins: dco_decode_list_prim_f_32_strict(arr[13]),
    );
  }

  @protected
  FramingAspectRatio dco_decode_framing_aspect_ratio(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return FramingAspectRatio.values[raw as int];
  }

  @protected
  FramingMaskOpacity dco_decode_framing_mask_opacity(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return FramingMaskOpacity.values[raw as int];
  }

  @protected
  FramingSpec dco_decode_framing_spec(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 2)
      throw Exception('unexpected arr length: expect 2 but see ${arr.length}');
    return FramingSpec(
      cropFactor: dco_decode_f_32(arr[0]),
      aspect: dco_decode_aspect_frame(arr[1]),
    );
  }

  @protected
  FrbInteractiveLodKind dco_decode_frb_interactive_lod_kind(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return FrbInteractiveLodKind.values[raw as int];
  }

  @protected
  FrbInteractiveLodMode dco_decode_frb_interactive_lod_mode(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 2)
      throw Exception('unexpected arr length: expect 2 but see ${arr.length}');
    return FrbInteractiveLodMode(
      kind: dco_decode_frb_interactive_lod_kind(arr[0]),
      scrubbingDivisor: dco_decode_u_32(arr[1]),
    );
  }

  @protected
  FrbLutExportArtifact dco_decode_frb_lut_export_artifact(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 2)
      throw Exception('unexpected arr length: expect 2 but see ${arr.length}');
    return FrbLutExportArtifact(
      relativePath: dco_decode_String(arr[0]),
      bytes: dco_decode_list_prim_u_8_strict(arr[1]),
    );
  }

  @protected
  FrbLutExportFormat dco_decode_frb_lut_export_format(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return FrbLutExportFormat.values[raw as int];
  }

  @protected
  FrbLutExportQaSummary dco_decode_frb_lut_export_qa_summary(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 8)
      throw Exception('unexpected arr length: expect 8 but see ${arr.length}');
    return FrbLutExportQaSummary(
      dimension: dco_decode_u_32(arr[0]),
      negativeJacobianCells: dco_decode_u_32(arr[1]),
      neutralReversals: dco_decode_u_32(arr[2]),
      maxSecondDiff: dco_decode_f_32(arr[3]),
      meanDeltaE00: dco_decode_f_32(arr[4]),
      p99DeltaE00: dco_decode_f_32(arr[5]),
      maxDeltaE00: dco_decode_f_32(arr[6]),
      lowSplitDimensionWarning: dco_decode_bool(arr[7]),
    );
  }

  @protected
  FrbLutExportRequest dco_decode_frb_lut_export_request(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 12)
      throw Exception('unexpected arr length: expect 12 but see ${arr.length}');
    return FrbLutExportRequest(
      recipe: dco_decode_film_recipe(arr[0]),
      stockId: dco_decode_opt_box_autoadd_film_stock_id(arr[1]),
      title: dco_decode_String(arr[2]),
      fileStem: dco_decode_String(arr[3]),
      format: dco_decode_frb_lut_export_format(arr[4]),
      inputSpace: dco_decode_lut_input_space(arr[5]),
      outputSpace: dco_decode_output_color_space(arr[6]),
      dimension: dco_decode_u_32(arr[7]),
      haldLevel: dco_decode_u_8(arr[8]),
      headerProfile: dco_decode_lut_header_profile(arr[9]),
      sdrHeadroomStops: dco_decode_opt_box_autoadd_f_32(arr[10]),
      runQa: dco_decode_bool(arr[11]),
    );
  }

  @protected
  FrbLutExportResult dco_decode_frb_lut_export_result(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 3)
      throw Exception('unexpected arr length: expect 3 but see ${arr.length}');
    return FrbLutExportResult(
      artifacts: dco_decode_list_frb_lut_export_artifact(arr[0]),
      qa: dco_decode_opt_box_autoadd_frb_lut_export_qa_summary(arr[1]),
      summary: dco_decode_String(arr[2]),
    );
  }

  @protected
  FrbPhotoEditDocument dco_decode_frb_photo_edit_document(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 13)
      throw Exception('unexpected arr length: expect 13 but see ${arr.length}');
    return FrbPhotoEditDocument(
      format: dco_decode_filmic_document_format(arr[0]),
      fileExtension: dco_decode_String(arr[1]),
      nextModifierId: dco_decode_u_64(arr[2]),
      negative: dco_decode_negative_develop_state(arr[3]),
      stock: dco_decode_film_sim_look(arr[4]),
      modifiers: dco_decode_list_frb_recipe_modifier(arr[5]),
      colorCurves: dco_decode_opt_box_autoadd_color_curves_config(arr[6]),
      gamutWarningSpace: dco_decode_gamut_warning_space(arr[7]),
      channelIsolationMode: dco_decode_channel_isolation_mode(arr[8]),
      dehazeMode: dco_decode_dehaze_mode(arr[9]),
      graduatedNd: dco_decode_opt_box_autoadd_graduated_nd_recipe(arr[10]),
      localContrastMode: dco_decode_local_contrast_mode(arr[11]),
      localLaplacianConfig:
          dco_decode_opt_box_autoadd_local_laplacian_config(arr[12]),
    );
  }

  @protected
  FrbPrintFrameVisibility dco_decode_frb_print_frame_visibility(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 3)
      throw Exception('unexpected arr length: expect 3 but see ${arr.length}');
    return FrbPrintFrameVisibility(
      showFilmSimulation: dco_decode_bool(arr[0]),
      showExposureMetadata: dco_decode_bool(arr[1]),
      showCaptionLabel: dco_decode_bool(arr[2]),
    );
  }

  @protected
  FrbRecipeModifier dco_decode_frb_recipe_modifier(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 39)
      throw Exception('unexpected arr length: expect 39 but see ${arr.length}');
    return FrbRecipeModifier(
      id: dco_decode_u_64(arr[0]),
      enabled: dco_decode_bool(arr[1]),
      strength: dco_decode_f_32(arr[2]),
      blendMode: dco_decode_modifier_blend_mode(arr[3]),
      kind: dco_decode_modifier_kind(arr[4]),
      stageScope: dco_decode_modifier_stage_scope(arr[5]),
      mediaSupport: dco_decode_modifier_media_support(arr[6]),
      supportsStripToZero: dco_decode_bool(arr[7]),
      allowedWhileRollLocked: dco_decode_bool(arr[8]),
      grainGauge: dco_decode_film_format_gauge(arr[9]),
      grainRoughness: dco_decode_f_32(arr[10]),
      grainColorCorrelation: dco_decode_f_32(arr[11]),
      halationBounces: dco_decode_u_32(arr[12]),
      halationResponseMode: dco_decode_halation_response_mode(arr[13]),
      mistProfile: dco_decode_optical_mist_profile(arr[14]),
      mistScale: dco_decode_f_32(arr[15]),
      mistWarmth: dco_decode_f_32(arr[16]),
      spectralGlassFilter: dco_decode_spectral_glass_filter(arr[17]),
      monoContrastFilter: dco_decode_mono_contrast_filter(arr[18]),
      infraredMode: dco_decode_infrared_mode(arr[19]),
      flareAnamorphicStreak: dco_decode_f_32(arr[20]),
      flareStreakTint: dco_decode_anamorphic_coating(arr[21]),
      flareGhostIntensity: dco_decode_f_32(arr[22]),
      flareSpectralDispersion: dco_decode_f_32(arr[23]),
      flareApertureBlades: dco_decode_aperture_blade_count(arr[24]),
      denoiseLuma: dco_decode_f_32(arr[25]),
      denoiseChroma: dco_decode_f_32(arr[26]),
      pushPullStops: dco_decode_f_32(arr[27]),
      crossProcessMode: dco_decode_cross_process_mode(arr[28]),
      bleachBypassMode: dco_decode_bleach_bypass_mode(arr[29]),
      paperToner: dco_decode_darkroom_toner(arr[30]),
      paperTonerBalance: dco_decode_f_32(arr[31]),
      solarizationMode: dco_decode_solarization_mode(arr[32]),
      solarizationThreshold: dco_decode_f_32(arr[33]),
      customLutTitle: dco_decode_String(arr[34]),
      customLutPath: dco_decode_opt_String(arr[35]),
      printFrameStyle: dco_decode_photo_frame_style(arr[36]),
      printFrameVisibility: dco_decode_frb_print_frame_visibility(arr[37]),
      printFrameCaptionLabel: dco_decode_String(arr[38]),
    );
  }

  @protected
  FrbSavedFilterStackDocument dco_decode_frb_saved_filter_stack_document(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 5)
      throw Exception('unexpected arr length: expect 5 but see ${arr.length}');
    return FrbSavedFilterStackDocument(
      format: dco_decode_filmic_document_format(arr[0]),
      fileExtension: dco_decode_String(arr[1]),
      name: dco_decode_String(arr[2]),
      description: dco_decode_String(arr[3]),
      modifiers: dco_decode_list_frb_recipe_modifier(arr[4]),
    );
  }

  @protected
  FrbVideoGradeKeyframe dco_decode_frb_video_grade_keyframe(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 7)
      throw Exception('unexpected arr length: expect 7 but see ${arr.length}');
    return FrbVideoGradeKeyframe(
      timeFraction: dco_decode_f_32(arr[0]),
      stockId: dco_decode_opt_box_autoadd_film_stock_id(arr[1]),
      recipe: dco_decode_film_recipe(arr[2]),
      cropZoom: dco_decode_f_32(arr[3]),
      panX: dco_decode_f_32(arr[4]),
      panY: dco_decode_f_32(arr[5]),
      easing: dco_decode_keyframe_easing(arr[6]),
    );
  }

  @protected
  FrbWindowsCameraDevice dco_decode_frb_windows_camera_device(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 3)
      throw Exception('unexpected arr length: expect 3 but see ${arr.length}');
    return FrbWindowsCameraDevice(
      friendlyName: dco_decode_String(arr[0]),
      alternativeName: dco_decode_opt_String(arr[1]),
      lensFacing: dco_decode_lens_facing(arr[2]),
    );
  }

  @protected
  FrbWindowsCameraFormat dco_decode_frb_windows_camera_format(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 4)
      throw Exception('unexpected arr length: expect 4 but see ${arr.length}');
    return FrbWindowsCameraFormat(
      codecOrPixelFormat: dco_decode_String(arr[0]),
      width: dco_decode_u_32(arr[1]),
      height: dco_decode_u_32(arr[2]),
      maxFps: dco_decode_f_32(arr[3]),
    );
  }

  @protected
  FreeformSplineCurve dco_decode_freeform_spline_curve(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 1)
      throw Exception('unexpected arr length: expect 1 but see ${arr.length}');
    return FreeformSplineCurve(
      points: dco_decode_list_spline_control_point(arr[0]),
    );
  }

  @protected
  GamutWarningSpace dco_decode_gamut_warning_space(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return GamutWarningSpace.values[raw as int];
  }

  @protected
  GpsCoordinates dco_decode_gps_coordinates(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 4)
      throw Exception('unexpected arr length: expect 4 but see ${arr.length}');
    return GpsCoordinates(
      latitudeDeg: dco_decode_f_64(arr[0]),
      longitudeDeg: dco_decode_f_64(arr[1]),
      altitudeM: dco_decode_opt_box_autoadd_f_64(arr[2]),
      timestampUtcUnixS: dco_decode_opt_box_autoadd_u_64(arr[3]),
    );
  }

  @protected
  GpsTaggingMode dco_decode_gps_tagging_mode(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return GpsTaggingMode.values[raw as int];
  }

  @protected
  GraduatedNdRecipe dco_decode_graduated_nd_recipe(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 6)
      throw Exception('unexpected arr length: expect 6 but see ${arr.length}');
    return GraduatedNdRecipe(
      densityStops: dco_decode_f_32(arr[0]),
      anchorX: dco_decode_f_32(arr[1]),
      anchorY: dco_decode_f_32(arr[2]),
      angleDeg: dco_decode_f_32(arr[3]),
      softness: dco_decode_f_32(arr[4]),
      tintRgb: dco_decode_f_32_array_3(arr[5]),
    );
  }

  @protected
  GravitySource dco_decode_gravity_source(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return GravitySource.values[raw as int];
  }

  @protected
  GravityVector dco_decode_gravity_vector(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 4)
      throw Exception('unexpected arr length: expect 4 but see ${arr.length}');
    return GravityVector(
      x: dco_decode_f_32(arr[0]),
      y: dco_decode_f_32(arr[1]),
      z: dco_decode_f_32(arr[2]),
      source: dco_decode_gravity_source(arr[3]),
    );
  }

  @protected
  HalationResponseMode dco_decode_halation_response_mode(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return HalationResponseMode.values[raw as int];
  }

  @protected
  HardwareFaceRect dco_decode_hardware_face_rect(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 5)
      throw Exception('unexpected arr length: expect 5 but see ${arr.length}');
    return HardwareFaceRect(
      centerXNorm: dco_decode_f_32(arr[0]),
      centerYNorm: dco_decode_f_32(arr[1]),
      widthNorm: dco_decode_f_32(arr[2]),
      heightNorm: dco_decode_f_32(arr[3]),
      confidence: dco_decode_f_32(arr[4]),
    );
  }

  @protected
  HardwareLogSource dco_decode_hardware_log_source(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return HardwareLogSource.values[raw as int];
  }

  @protected
  HighlightReconstructConfig dco_decode_highlight_reconstruct_config(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 4)
      throw Exception('unexpected arr length: expect 4 but see ${arr.length}');
    return HighlightReconstructConfig(
      mode: dco_decode_highlight_reconstruct_mode(arr[0]),
      whiteLevelScale: dco_decode_f_32(arr[1]),
      desatStrength: dco_decode_f_32(arr[2]),
      softness: dco_decode_f_32(arr[3]),
    );
  }

  @protected
  HighlightReconstructMode dco_decode_highlight_reconstruct_mode(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return HighlightReconstructMode.values[raw as int];
  }

  @protected
  HorizonLevelMode dco_decode_horizon_level_mode(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return HorizonLevelMode.values[raw as int];
  }

  @protected
  HorizonLevelState dco_decode_horizon_level_state(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 6)
      throw Exception('unexpected arr length: expect 6 but see ${arr.length}');
    return HorizonLevelState(
      orientation: dco_decode_capture_orientation(arr[0]),
      mode: dco_decode_horizon_level_mode(arr[1]),
      rollDegrees: dco_decode_f_32(arr[2]),
      plumbXNorm: dco_decode_f_32(arr[3]),
      plumbYNorm: dco_decode_f_32(arr[4]),
      isLevel: dco_decode_bool(arr[5]),
    );
  }

  @protected
  int dco_decode_i_16(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as int;
  }

  @protected
  int dco_decode_i_32(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as int;
  }

  @protected
  PlatformInt64 dco_decode_i_64(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dcoDecodeI64(raw);
  }

  @protected
  ImuOrientationState dco_decode_imu_orientation_state(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 7)
      throw Exception('unexpected arr length: expect 7 but see ${arr.length}');
    return ImuOrientationState(
      initialized: dco_decode_bool(arr[0]),
      rollDeg: dco_decode_f_64(arr[1]),
      pitchDeg: dco_decode_f_64(arr[2]),
      gyroMotionMagnitudeRadS: dco_decode_f_64(arr[3]),
      filteredGravityX: dco_decode_f_64(arr[4]),
      filteredGravityY: dco_decode_f_64(arr[5]),
      filteredGravityZ: dco_decode_f_64(arr[6]),
    );
  }

  @protected
  ImuSampleInput dco_decode_imu_sample_input(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 8)
      throw Exception('unexpected arr length: expect 8 but see ${arr.length}');
    return ImuSampleInput(
      accelX: dco_decode_f_64(arr[0]),
      accelY: dco_decode_f_64(arr[1]),
      accelZ: dco_decode_f_64(arr[2]),
      gyroXRadS: dco_decode_f_64(arr[3]),
      gyroYRadS: dco_decode_f_64(arr[4]),
      gyroZRadS: dco_decode_f_64(arr[5]),
      dtSeconds: dco_decode_f_64(arr[6]),
      complementaryAlpha: dco_decode_f_64(arr[7]),
    );
  }

  @protected
  InfraredMode dco_decode_infrared_mode(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return InfraredMode.values[raw as int];
  }

  @protected
  KeyframeEasing dco_decode_keyframe_easing(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return KeyframeEasing.values[raw as int];
  }

  @protected
  LensCorrectionMode dco_decode_lens_correction_mode(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return LensCorrectionMode.values[raw as int];
  }

  @protected
  LensFacing dco_decode_lens_facing(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return LensFacing.values[raw as int];
  }

  @protected
  LensRoute dco_decode_lens_route(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 4)
      throw Exception('unexpected arr length: expect 4 but see ${arr.length}');
    return LensRoute(
      physicalCameraId: dco_decode_String(arr[0]),
      cropFactor: dco_decode_f_32(arr[1]),
      equivalentFocalMm: dco_decode_f_32(arr[2]),
      effectiveMegapixels: dco_decode_f_32(arr[3]),
    );
  }

  @protected
  List<String> dco_decode_list_String(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return (raw as List<dynamic>).map(dco_decode_String).toList();
  }

  @protected
  List<FilmRecipe> dco_decode_list_film_recipe(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return (raw as List<dynamic>).map(dco_decode_film_recipe).toList();
  }

  @protected
  List<FilmStockPreset> dco_decode_list_film_stock_preset(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return (raw as List<dynamic>).map(dco_decode_film_stock_preset).toList();
  }

  @protected
  List<FrbLutExportArtifact> dco_decode_list_frb_lut_export_artifact(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return (raw as List<dynamic>)
        .map(dco_decode_frb_lut_export_artifact)
        .toList();
  }

  @protected
  List<FrbRecipeModifier> dco_decode_list_frb_recipe_modifier(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return (raw as List<dynamic>).map(dco_decode_frb_recipe_modifier).toList();
  }

  @protected
  List<FrbVideoGradeKeyframe> dco_decode_list_frb_video_grade_keyframe(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return (raw as List<dynamic>)
        .map(dco_decode_frb_video_grade_keyframe)
        .toList();
  }

  @protected
  List<FrbWindowsCameraDevice> dco_decode_list_frb_windows_camera_device(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return (raw as List<dynamic>)
        .map(dco_decode_frb_windows_camera_device)
        .toList();
  }

  @protected
  List<FrbWindowsCameraFormat> dco_decode_list_frb_windows_camera_format(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return (raw as List<dynamic>)
        .map(dco_decode_frb_windows_camera_format)
        .toList();
  }

  @protected
  List<HardwareFaceRect> dco_decode_list_hardware_face_rect(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return (raw as List<dynamic>).map(dco_decode_hardware_face_rect).toList();
  }

  @protected
  List<LensRoute> dco_decode_list_lens_route(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return (raw as List<dynamic>).map(dco_decode_lens_route).toList();
  }

  @protected
  List<Uint16List> dco_decode_list_list_prim_u_16_strict(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return (raw as List<dynamic>)
        .map(dco_decode_list_prim_u_16_strict)
        .toList();
  }

  @protected
  List<Uint8List> dco_decode_list_list_prim_u_8_strict(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return (raw as List<dynamic>).map(dco_decode_list_prim_u_8_strict).toList();
  }

  @protected
  List<LocalAdjustmentLayer> dco_decode_list_local_adjustment_layer(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return (raw as List<dynamic>)
        .map(dco_decode_local_adjustment_layer)
        .toList();
  }

  @protected
  List<MagicMaskSeed> dco_decode_list_magic_mask_seed(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return (raw as List<dynamic>).map(dco_decode_magic_mask_seed).toList();
  }

  @protected
  List<ModifierKind> dco_decode_list_modifier_kind(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return (raw as List<dynamic>).map(dco_decode_modifier_kind).toList();
  }

  @protected
  List<PhysicalCamera> dco_decode_list_physical_camera(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return (raw as List<dynamic>).map(dco_decode_physical_camera).toList();
  }

  @protected
  List<double> dco_decode_list_prim_f_32_loose(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as List<double>;
  }

  @protected
  Float32List dco_decode_list_prim_f_32_strict(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as Float32List;
  }

  @protected
  List<int> dco_decode_list_prim_u_16_loose(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as List<int>;
  }

  @protected
  Uint16List dco_decode_list_prim_u_16_strict(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as Uint16List;
  }

  @protected
  List<int> dco_decode_list_prim_u_32_loose(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as List<int>;
  }

  @protected
  Uint32List dco_decode_list_prim_u_32_strict(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as Uint32List;
  }
}
