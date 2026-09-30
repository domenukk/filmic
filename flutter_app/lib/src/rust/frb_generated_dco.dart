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
  AspectFrame dco_decode_aspect_frame(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return AspectFrame.values[raw as int];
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
  CaptureFinishing dco_decode_box_autoadd_capture_finishing(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_capture_finishing(raw);
  }

  @protected
  DevelopedFrameManifest dco_decode_box_autoadd_developed_frame_manifest(
      dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_developed_frame_manifest(raw);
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
  GravityVector dco_decode_box_autoadd_gravity_vector(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_gravity_vector(raw);
  }

  @protected
  LensRoute dco_decode_box_autoadd_lens_route(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return dco_decode_lens_route(raw);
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
    if (arr.length != 3)
      throw Exception('unexpected arr length: expect 3 but see ${arr.length}');
    return CaptureFinishing(
      framing: dco_decode_framing_spec(arr[0]),
      orientation: dco_decode_tiff_orientation(arr[1]),
      output: dco_decode_output_resolution(arr[2]),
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
  DevelopedCaptureFile dco_decode_developed_capture_file(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 7)
      throw Exception('unexpected arr length: expect 7 but see ${arr.length}');
    return DevelopedCaptureFile(
      outputJpegPath: dco_decode_String(arr[0]),
      outputDngPath: dco_decode_opt_String(arr[1]),
      previewJpegBytes: dco_decode_list_prim_u_8_strict(arr[2]),
      ungradedPreviewJpegBytes: dco_decode_list_prim_u_8_strict(arr[3]),
      tier: dco_decode_capture_tier(arr[4]),
      plan: dco_decode_finishing_plan(arr[5]),
      manifest: dco_decode_developed_frame_manifest(arr[6]),
    );
  }

  @protected
  DevelopedFrameManifest dco_decode_developed_frame_manifest(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 7)
      throw Exception('unexpected arr length: expect 7 but see ${arr.length}');
    return DevelopedFrameManifest(
      formatVersion: dco_decode_u_32(arr[0]),
      width: dco_decode_u_32(arr[1]),
      height: dco_decode_u_32(arr[2]),
      executionBackend: dco_decode_String(arr[3]),
      processingTimeMs: dco_decode_f_32(arr[4]),
      scopes: dco_decode_frame_scopes(arr[5]),
      rawMetadata: dco_decode_opt_box_autoadd_raw_metadata_info(arr[6]),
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
  FilmExpiry dco_decode_film_expiry(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return FilmExpiry.values[raw as int];
  }

  @protected
  FilmRecipe dco_decode_film_recipe(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 76)
      throw Exception('unexpected arr length: expect 76 but see ${arr.length}');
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
      monoContrastFilter: dco_decode_mono_contrast_filter(arr[75]),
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
  HardwareLogSource dco_decode_hardware_log_source(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return HardwareLogSource.values[raw as int];
  }

  @protected
  int dco_decode_i_32(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw as int;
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
  List<PhysicalCamera> dco_decode_list_physical_camera(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return (raw as List<dynamic>).map(dco_decode_physical_camera).toList();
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
  ManifestCodecError dco_decode_manifest_codec_error(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 2)
      throw Exception('unexpected arr length: expect 2 but see ${arr.length}');
    return ManifestCodecError(
      kind: dco_decode_manifest_codec_error_kind(arr[0]),
      detail: dco_decode_String(arr[1]),
    );
  }

  @protected
  ManifestCodecErrorKind dco_decode_manifest_codec_error_kind(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return ManifestCodecErrorKind.values[raw as int];
  }

  @protected
  MonoContrastFilter dco_decode_mono_contrast_filter(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return MonoContrastFilter.values[raw as int];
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
  LensRoute? dco_decode_opt_box_autoadd_lens_route(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null ? null : dco_decode_box_autoadd_lens_route(raw);
  }

  @protected
  RawMetadataInfo? dco_decode_opt_box_autoadd_raw_metadata_info(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null ? null : dco_decode_box_autoadd_raw_metadata_info(raw);
  }

  @protected
  Uint8List? dco_decode_opt_list_prim_u_8_strict(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return raw == null ? null : dco_decode_list_prim_u_8_strict(raw);
  }

  @protected
  OutputResolution dco_decode_output_resolution(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return OutputResolution.values[raw as int];
  }

  @protected
  PhysicalCamera dco_decode_physical_camera(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 6)
      throw Exception('unexpected arr length: expect 6 but see ${arr.length}');
    return PhysicalCamera(
      cameraId: dco_decode_String(arr[0]),
      focalLengthMm: dco_decode_f_32(arr[1]),
      sensorWidthMm: dco_decode_f_32(arr[2]),
      sensorHeightMm: dco_decode_f_32(arr[3]),
      pixelWidth: dco_decode_u_32(arr[4]),
      pixelHeight: dco_decode_u_32(arr[5]),
    );
  }

  @protected
  PixelRect dco_decode_pixel_rect(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 4)
      throw Exception('unexpected arr length: expect 4 but see ${arr.length}');
    return PixelRect(
      x: dco_decode_u_32(arr[0]),
      y: dco_decode_u_32(arr[1]),
      width: dco_decode_u_32(arr[2]),
      height: dco_decode_u_32(arr[3]),
    );
  }

  @protected
  PixelSize dco_decode_pixel_size(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 2)
      throw Exception('unexpected arr length: expect 2 but see ${arr.length}');
    return PixelSize(
      width: dco_decode_u_32(arr[0]),
      height: dco_decode_u_32(arr[1]),
    );
  }

  @protected
  PreviewFit dco_decode_preview_fit(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return PreviewFit.values[raw as int];
  }

  @protected
  PushPull dco_decode_push_pull(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return PushPull.values[raw as int];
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
  RollCharacter dco_decode_roll_character(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 4)
      throw Exception('unexpected arr length: expect 4 but see ${arr.length}');
    return RollCharacter(
      batchSeed: dco_decode_u_64(arr[0]),
      expiry: dco_decode_film_expiry(arr[1]),
      pushPull: dco_decode_push_pull(arr[2]),
      authenticLeader: dco_decode_bool(arr[3]),
    );
  }

  @protected
  SensorRegion dco_decode_sensor_region(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 8)
      throw Exception('unexpected arr length: expect 8 but see ${arr.length}');
    return SensorRegion(
      left: dco_decode_u_32(arr[0]),
      top: dco_decode_u_32(arr[1]),
      right: dco_decode_u_32(arr[2]),
      bottom: dco_decode_u_32(arr[3]),
      centerX: dco_decode_u_32(arr[4]),
      centerY: dco_decode_u_32(arr[5]),
      normX: dco_decode_f_32(arr[6]),
      normY: dco_decode_f_32(arr[7]),
    );
  }

  @protected
  SyntheticScenePreset dco_decode_synthetic_scene_preset(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return SyntheticScenePreset.values[raw as int];
  }

  @protected
  TiffOrientation dco_decode_tiff_orientation(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    return TiffOrientation.values[raw as int];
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
  ViewPoint dco_decode_view_point(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 2)
      throw Exception('unexpected arr length: expect 2 but see ${arr.length}');
    return ViewPoint(
      xNorm: dco_decode_f_32(arr[0]),
      yNorm: dco_decode_f_32(arr[1]),
    );
  }

  @protected
  ViewTransform dco_decode_view_transform(dynamic raw) {
    // Codec=Dco (DartCObject based), see doc to use other codecs
    final arr = raw as List<dynamic>;
    if (arr.length != 11)
      throw Exception('unexpected arr length: expect 11 but see ${arr.length}');
    return ViewTransform(
      viewportWidth: dco_decode_f_32(arr[0]),
      viewportHeight: dco_decode_f_32(arr[1]),
      sensorWidth: dco_decode_u_32(arr[2]),
      sensorHeight: dco_decode_u_32(arr[3]),
      fit: dco_decode_preview_fit(arr[4]),
      cropFactor: dco_decode_f_32(arr[5]),
      aspect: dco_decode_aspect_frame(arr[6]),
      sensorOrientationDegrees: dco_decode_i_32(arr[7]),
      lensFacing: dco_decode_lens_facing(arr[8]),
      captureOrientation: dco_decode_capture_orientation(arr[9]),
      regionHalfSizeNorm: dco_decode_f_32(arr[10]),
    );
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
