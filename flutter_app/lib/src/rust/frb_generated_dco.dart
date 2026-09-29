// GENERATED PART FILE - DO NOT EDIT
// ignore_for_file: unused_import, unused_element, unnecessary_import, duplicate_ignore, invalid_use_of_internal_member, annotate_overrides, non_constant_identifier_names, curly_braces_in_flow_control_structures, prefer_const_literals_to_create_immutables, unused_field

part of 'frb_generated.dart';

abstract class RustLibApiImplDco extends RustLibApiImplPlatform {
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
  bool dco_decode_bool(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as bool;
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
  double dco_decode_f_32(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as double;
  }

  @protected
  FilmRecipe dco_decode_film_recipe(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 75)
      throw Exception('unexpected arr length: expect 75 but see ${arr.length}');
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
      filmStock: dco_decode_String(arr[26]),
      colorMatrix: dco_decode_list_prim_f_32_strict(arr[27]),
      name: dco_decode_String(arr[28]),
      author: dco_decode_String(arr[29]),
      description: dco_decode_String(arr[30]),
      peakingSensitivity: dco_decode_f_32(arr[31]),
      peakingColor: dco_decode_i_32(arr[32]),
      zebraStripesEnabled: dco_decode_bool(arr[33]),
      falseColorEnabled: dco_decode_bool(arr[34]),
      waveformEnabled: dco_decode_bool(arr[35]),
      curvesToeR: dco_decode_f_32(arr[36]),
      curvesToeG: dco_decode_f_32(arr[37]),
      curvesToeB: dco_decode_f_32(arr[38]),
      curvesShoulderR: dco_decode_f_32(arr[39]),
      curvesShoulderG: dco_decode_f_32(arr[40]),
      curvesShoulderB: dco_decode_f_32(arr[41]),
      hslSatReds: dco_decode_f_32(arr[42]),
      hslSatOranges: dco_decode_f_32(arr[43]),
      hslSatYellows: dco_decode_f_32(arr[44]),
      hslSatGreens: dco_decode_f_32(arr[45]),
      hslSatCyans: dco_decode_f_32(arr[46]),
      hslSatBlues: dco_decode_f_32(arr[47]),
      hslSatPurples: dco_decode_f_32(arr[48]),
      hslSatMagentas: dco_decode_f_32(arr[49]),
      hslLumReds: dco_decode_f_32(arr[50]),
      hslLumOranges: dco_decode_f_32(arr[51]),
      hslLumYellows: dco_decode_f_32(arr[52]),
      hslLumGreens: dco_decode_f_32(arr[53]),
      hslLumCyans: dco_decode_f_32(arr[54]),
      hslLumBlues: dco_decode_f_32(arr[55]),
      hslLumPurples: dco_decode_f_32(arr[56]),
      hslLumMagentas: dco_decode_f_32(arr[57]),
      splitShadowHue: dco_decode_f_32(arr[58]),
      splitShadowSaturation: dco_decode_f_32(arr[59]),
      splitHighlightHue: dco_decode_f_32(arr[60]),
      splitHighlightSaturation: dco_decode_f_32(arr[61]),
      splitBalance: dco_decode_f_32(arr[62]),
      time: dco_decode_f_32(arr[63]),
      logMode: dco_decode_i_32(arr[64]),
      tonemapMode: dco_decode_i_32(arr[65]),
      blackLevel: dco_decode_f_32(arr[66]),
      isRaw: dco_decode_i_32(arr[67]),
      colorSpace: dco_decode_String(arr[68]),
      dpcThreshold: dco_decode_f_32(arr[69]),
      gicThreshold: dco_decode_f_32(arr[70]),
      lensShadingR: dco_decode_f_32(arr[71]),
      lensShadingG: dco_decode_f_32(arr[72]),
      lensShadingB: dco_decode_f_32(arr[73]),
      localTonemapStrength: dco_decode_f_32(arr[74]),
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
  FrameScopes dco_decode_frame_scopes(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 12)
      throw Exception('unexpected arr length: expect 12 but see ${arr.length}');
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
    );
  }

  @protected
  int dco_decode_i_32(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as int;
  }

  @protected
  List<FilmStockPreset> dco_decode_list_film_stock_preset(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return (raw as List<dynamic>).map(dco_decode_film_stock_preset).toList();
  }

  @protected
  List<Uint8List> dco_decode_list_list_prim_u_8_strict(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return (raw as List<dynamic>).map(dco_decode_list_prim_u_8_strict).toList();
  }

  @protected
  Float32List dco_decode_list_prim_f_32_strict(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as Float32List;
  }

  @protected
  Uint16List dco_decode_list_prim_u_16_strict(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as Uint16List;
  }

  @protected
  Uint32List dco_decode_list_prim_u_32_strict(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as Uint32List;
  }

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
  String? dco_decode_opt_String(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null ? null : dco_decode_String(raw);
  }

  @protected
  FilmStockId? dco_decode_opt_box_autoadd_film_stock_id(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null ? null : dco_decode_box_autoadd_film_stock_id(raw);
  }

  @protected
  Uint8List? dco_decode_opt_list_prim_u_8_strict(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null ? null : dco_decode_list_prim_u_8_strict(raw);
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
  SyntheticScenePreset dco_decode_synthetic_scene_preset(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return SyntheticScenePreset.values[raw as int];
  }

  @protected
  ToneCurveSamples dco_decode_tone_curve_samples(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 5)
      throw Exception('unexpected arr length: expect 5 but see ${arr.length}');
    return ToneCurveSamples(
      xAxis: dco_decode_list_prim_f_32_strict(arr[0]),
      masterLuma: dco_decode_list_prim_f_32_strict(arr[1]),
      red: dco_decode_list_prim_f_32_strict(arr[2]),
      green: dco_decode_list_prim_f_32_strict(arr[3]),
      blue: dco_decode_list_prim_f_32_strict(arr[4]),
    );
  }

  @protected
  int dco_decode_u_16(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as int;
  }

  @protected
  int dco_decode_u_32(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as int;
  }

  @protected
  BigInt dco_decode_u_64(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dcoDecodeU64(raw);
  }

  @protected
  int dco_decode_u_8(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as int;
  }

  @protected
  void dco_decode_unit(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return;
  }

  @protected
  WaveformColumn dco_decode_waveform_column(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 9)
      throw Exception('unexpected arr length: expect 9 but see ${arr.length}');
    return WaveformColumn(
      xNorm: dco_decode_f_32(arr[0]),
      minIre: dco_decode_f_32(arr[1]),
      p10Ire: dco_decode_f_32(arr[2]),
      medianIre: dco_decode_f_32(arr[3]),
      p90Ire: dco_decode_f_32(arr[4]),
      maxIre: dco_decode_f_32(arr[5]),
      meanRIre: dco_decode_f_32(arr[6]),
      meanGIre: dco_decode_f_32(arr[7]),
      meanBIre: dco_decode_f_32(arr[8]),
    );
  }
}
