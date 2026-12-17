// GENERATED PART FILE - DO NOT EDIT
// ignore_for_file: unused_import, unused_element, unnecessary_import, duplicate_ignore, invalid_use_of_internal_member, annotate_overrides, non_constant_identifier_names, curly_braces_in_flow_control_structures, prefer_const_literals_to_create_immutables, unused_field

part of 'frb_generated.dart';

abstract class RustLibApiImplWire3 extends RustLibApiImplWire2
    implements RustLibApi {
  RustLibApiImplWire3({
    required super.handler,
    required super.wire,
    required super.generalizedFrbRustBinding,
    required super.portManager,
  });

  @override
  String crateApiEncodeRecipeWebShareUrl(
      {required String baseUrl, required FilmRecipe recipe}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_String(baseUrl, serializer);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 62)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_String,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiEncodeRecipeWebShareUrlConstMeta,
      argValues: [baseUrl, recipe],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiEncodeRecipeWebShareUrlConstMeta =>
      const TaskConstMeta(
        debugName: "encode_recipe_web_share_url",
        argNames: ["baseUrl", "recipe"],
      );

  @override
  Uint8List crateApiVideoEncodeRgb8ToBmpWithOptions(
      {required List<int> rgbBytes,
      required int width,
      required int height,
      required bool topDown,
      required int bitsPerPixel}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(rgbBytes, serializer);
        sse_encode_u_32(width, serializer);
        sse_encode_u_32(height, serializer);
        sse_encode_bool(topDown, serializer);
        sse_encode_u_16(bitsPerPixel, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 63)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_list_prim_u_8_strict,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiVideoEncodeRgb8ToBmpWithOptionsConstMeta,
      argValues: [rgbBytes, width, height, topDown, bitsPerPixel],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiVideoEncodeRgb8ToBmpWithOptionsConstMeta =>
      const TaskConstMeta(
        debugName: "encode_rgb8_to_bmp_with_options",
        argNames: ["rgbBytes", "width", "height", "topDown", "bitsPerPixel"],
      );

  @override
  Uint8List crateApiVideoEncodeRgbToBmpBytes(
      {required List<int> rgbBytes, required int width, required int height}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(rgbBytes, serializer);
        sse_encode_u_32(width, serializer);
        sse_encode_u_32(height, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 64)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_list_prim_u_8_strict,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiVideoEncodeRgbToBmpBytesConstMeta,
      argValues: [rgbBytes, width, height],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiVideoEncodeRgbToBmpBytesConstMeta =>
      const TaskConstMeta(
        debugName: "encode_rgb_to_bmp_bytes",
        argNames: ["rgbBytes", "width", "height"],
      );

  @override
  Uint8List crateApiVideoEncodeSolidPosterBmpBytes(
      {required int width,
      required int height,
      required int r,
      required int g,
      required int b}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_u_32(width, serializer);
        sse_encode_u_32(height, serializer);
        sse_encode_u_8(r, serializer);
        sse_encode_u_8(g, serializer);
        sse_encode_u_8(b, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 65)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_list_prim_u_8_strict,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiVideoEncodeSolidPosterBmpBytesConstMeta,
      argValues: [width, height, r, g, b],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiVideoEncodeSolidPosterBmpBytesConstMeta =>
      const TaskConstMeta(
        debugName: "encode_solid_poster_bmp_bytes",
        argNames: ["width", "height", "r", "g", "b"],
      );

  @override
  Future<AutoGeometrySuggestion>
      crateApiGradingToolsEstimateAutoHorizonAndKeystone(
          {required List<int> photoBytes}) {
    return handler.executeNormal(NormalTask(
      callFfi: (port_) {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(photoBytes, serializer);
        pdeCallFfi(generalizedFrbRustBinding, serializer,
            funcId: 66, port: port_);
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_auto_geometry_suggestion,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiGradingToolsEstimateAutoHorizonAndKeystoneConstMeta,
      argValues: [photoBytes],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiGradingToolsEstimateAutoHorizonAndKeystoneConstMeta =>
          const TaskConstMeta(
            debugName: "estimate_auto_horizon_and_keystone",
            argNames: ["photoBytes"],
          );

  @override
  AfTrackingUpdate crateApiCaptureEvaluateAfSubjectTracking(
      {required List<int> rgbBytes, required AfTrackingRequest request}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(rgbBytes, serializer);
        sse_encode_box_autoadd_af_tracking_request(request, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 67)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_af_tracking_update,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiCaptureEvaluateAfSubjectTrackingConstMeta,
      argValues: [rgbBytes, request],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiCaptureEvaluateAfSubjectTrackingConstMeta =>
      const TaskConstMeta(
        debugName: "evaluate_af_subject_tracking",
        argNames: ["rgbBytes", "request"],
      );

  @override
  HorizonLevelState crateApiCaptureEvaluateHorizonLevel(
      {required GravityVector gravity, required HorizonLevelState previous}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_gravity_vector(gravity, serializer);
        sse_encode_box_autoadd_horizon_level_state(previous, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 68)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_horizon_level_state,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiCaptureEvaluateHorizonLevelConstMeta,
      argValues: [gravity, previous],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiCaptureEvaluateHorizonLevelConstMeta =>
      const TaskConstMeta(
        debugName: "evaluate_horizon_level",
        argNames: ["gravity", "previous"],
      );

  @override
  double crateApiVideoEvaluateKeyframeEasing(
      {required KeyframeEasing easing, required double t}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_keyframe_easing(easing, serializer);
        sse_encode_f_32(t, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 69)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_f_32,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiVideoEvaluateKeyframeEasingConstMeta,
      argValues: [easing, t],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiVideoEvaluateKeyframeEasingConstMeta =>
      const TaskConstMeta(
        debugName: "evaluate_keyframe_easing",
        argNames: ["easing", "t"],
      );

  @override
  ToneCurveSamples crateApiEvaluateRecipeToneCurves(
      {required FilmRecipe recipe, required int numPoints}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_u_32(numPoints, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 70)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_tone_curve_samples,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiEvaluateRecipeToneCurvesConstMeta,
      argValues: [recipe, numPoints],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiEvaluateRecipeToneCurvesConstMeta =>
      const TaskConstMeta(
        debugName: "evaluate_recipe_tone_curves",
        argNames: ["recipe", "numPoints"],
      );

  @override
  String crateApiCaptureExportAcesCctLookCubeLut(
      {required FilmRecipe recipe,
      FilmStockId? stockId,
      required String title}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
        sse_encode_String(title, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 71)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_String,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiCaptureExportAcesCctLookCubeLutConstMeta,
      argValues: [recipe, stockId, title],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiCaptureExportAcesCctLookCubeLutConstMeta =>
      const TaskConstMeta(
        debugName: "export_aces_cct_look_cube_lut",
        argNames: ["recipe", "stockId", "title"],
      );

  @override
  FrbLutExportResult crateApiLutExportExportRecipeLutBundle(
      {required FrbLutExportRequest request}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_frb_lut_export_request(request, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 72)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_frb_lut_export_result,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiLutExportExportRecipeLutBundleConstMeta,
      argValues: [request],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiLutExportExportRecipeLutBundleConstMeta =>
      const TaskConstMeta(
        debugName: "export_recipe_lut_bundle",
        argNames: ["request"],
      );

  @override
  String crateApiVideoExportSrgbRecipeCubeLut(
      {required FilmRecipe recipe,
      FilmStockId? stockId,
      required int dimension}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
        sse_encode_u_32(dimension, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 73)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_String,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiVideoExportSrgbRecipeCubeLutConstMeta,
      argValues: [recipe, stockId, dimension],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiVideoExportSrgbRecipeCubeLutConstMeta =>
      const TaskConstMeta(
        debugName: "export_srgb_recipe_cube_lut",
        argNames: ["recipe", "stockId", "dimension"],
      );

  @override
  Uint8List crateApiExportSyntheticRawDng(
      {required SyntheticScenePreset scene,
      required int width,
      required int height,
      required int iso,
      required double shutterSpeedS,
      required double focusDistanceM}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_synthetic_scene_preset(scene, serializer);
        sse_encode_u_32(width, serializer);
        sse_encode_u_32(height, serializer);
        sse_encode_u_32(iso, serializer);
        sse_encode_f_32(shutterSpeedS, serializer);
        sse_encode_f_32(focusDistanceM, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 74)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_list_prim_u_8_strict,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiExportSyntheticRawDngConstMeta,
      argValues: [scene, width, height, iso, shutterSpeedS, focusDistanceM],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiExportSyntheticRawDngConstMeta =>
      const TaskConstMeta(
        debugName: "export_synthetic_raw_dng",
        argNames: [
          "scene",
          "width",
          "height",
          "iso",
          "shutterSpeedS",
          "focusDistanceM"
        ],
      );

  @override
  FilmRecipe crateApiSsotRecipeEditDocApiExtractFilmRecipePresetFromDocument(
      {required FrbPhotoEditDocument doc, required bool includePointColor}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_frb_photo_edit_document(doc, serializer);
        sse_encode_bool(includePointColor, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 75)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_film_recipe,
        decodeErrorData: null,
      ),
      constMeta:
          kCrateApiSsotRecipeEditDocApiExtractFilmRecipePresetFromDocumentConstMeta,
      argValues: [doc, includePointColor],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiSsotRecipeEditDocApiExtractFilmRecipePresetFromDocumentConstMeta =>
          const TaskConstMeta(
            debugName: "extract_film_recipe_preset_from_document",
            argNames: ["doc", "includePointColor"],
          );

  @override
  FilmRecipe crateApiSsotRecipeExtractFilmSimRecipe(
      {required FilmRecipe recipe}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 76)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_film_recipe,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiSsotRecipeExtractFilmSimRecipeConstMeta,
      argValues: [recipe],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiSsotRecipeExtractFilmSimRecipeConstMeta =>
      const TaskConstMeta(
        debugName: "extract_film_sim_recipe",
        argNames: ["recipe"],
      );

  @override
  FrbSavedFilterStackDocument
      crateApiSsotRecipeEditDocApiExtractFilterStackFromDocument(
          {required FrbPhotoEditDocument doc,
          required String name,
          required String description}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_frb_photo_edit_document(doc, serializer);
        sse_encode_String(name, serializer);
        sse_encode_String(description, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 77)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_frb_saved_filter_stack_document,
        decodeErrorData: null,
      ),
      constMeta:
          kCrateApiSsotRecipeEditDocApiExtractFilterStackFromDocumentConstMeta,
      argValues: [doc, name, description],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiSsotRecipeEditDocApiExtractFilterStackFromDocumentConstMeta =>
          const TaskConstMeta(
            debugName: "extract_filter_stack_from_document",
            argNames: ["doc", "name", "description"],
          );

  @override
  Future<ExtractedPhotoLook> crateApiGradingToolsExtractLookFromReferencePhoto(
      {required List<int> photoBytes}) {
    return handler.executeNormal(NormalTask(
      callFfi: (port_) {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(photoBytes, serializer);
        pdeCallFfi(generalizedFrbRustBinding, serializer,
            funcId: 78, port: port_);
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_extracted_photo_look,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiGradingToolsExtractLookFromReferencePhotoConstMeta,
      argValues: [photoBytes],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiGradingToolsExtractLookFromReferencePhotoConstMeta =>
          const TaskConstMeta(
            debugName: "extract_look_from_reference_photo",
            argNames: ["photoBytes"],
          );

  @override
  String? crateApiCaptureMetadataEditExtractPhotoUserCaption(
      {required List<int> photoBytes}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(photoBytes, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 79)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_opt_String,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiCaptureMetadataEditExtractPhotoUserCaptionConstMeta,
      argValues: [photoBytes],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiCaptureMetadataEditExtractPhotoUserCaptionConstMeta =>
          const TaskConstMeta(
            debugName: "extract_photo_user_caption",
            argNames: ["photoBytes"],
          );

  @override
  FilmRecipe crateApiCaptureExtractRecipeFromPhotoBytes(
      {required List<int> jpegOrDngBytes}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(jpegOrDngBytes, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 80)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_film_recipe,
        decodeErrorData: sse_decode_capture_error,
      ),
      constMeta: kCrateApiCaptureExtractRecipeFromPhotoBytesConstMeta,
      argValues: [jpegOrDngBytes],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiCaptureExtractRecipeFromPhotoBytesConstMeta =>
      const TaskConstMeta(
        debugName: "extract_recipe_from_photo_bytes",
        argNames: ["jpegOrDngBytes"],
      );

  @override
  EngineStatusInfo crateApiFilmicEngineInfo() {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 81)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_engine_status_info,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiFilmicEngineInfoConstMeta,
      argValues: [],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiFilmicEngineInfoConstMeta => const TaskConstMeta(
        debugName: "filmic_engine_info",
        argNames: [],
      );

  @override
  Future<String> crateApiGradingToolsFitCubeLutFromBeforeAfterPhotos(
      {required List<int> beforeBytes,
      required List<int> afterBytes,
      required String title}) {
    return handler.executeNormal(NormalTask(
      callFfi: (port_) {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(beforeBytes, serializer);
        sse_encode_list_prim_u_8_loose(afterBytes, serializer);
        sse_encode_String(title, serializer);
        pdeCallFfi(generalizedFrbRustBinding, serializer,
            funcId: 82, port: port_);
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_String,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiGradingToolsFitCubeLutFromBeforeAfterPhotosConstMeta,
      argValues: [beforeBytes, afterBytes, title],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiGradingToolsFitCubeLutFromBeforeAfterPhotosConstMeta =>
          const TaskConstMeta(
            debugName: "fit_cube_lut_from_before_after_photos",
            argNames: ["beforeBytes", "afterBytes", "title"],
          );

  @override
  String crateApiCaptureFormatFmcCaptureStem(
      {required CaptureTimestamp timestamp, required int sequence}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_capture_timestamp(timestamp, serializer);
        sse_encode_u_32(sequence, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 83)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_String,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiCaptureFormatFmcCaptureStemConstMeta,
      argValues: [timestamp, sequence],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiCaptureFormatFmcCaptureStemConstMeta =>
      const TaskConstMeta(
        debugName: "format_fmc_capture_stem",
        argNames: ["timestamp", "sequence"],
      );

  @override
  String crateApiCaptureMetadataEditFormatGpsDms(
      {required double latitude, required double longitude}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_f_64(latitude, serializer);
        sse_encode_f_64(longitude, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 84)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_String,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiCaptureMetadataEditFormatGpsDmsConstMeta,
      argValues: [latitude, longitude],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiCaptureMetadataEditFormatGpsDmsConstMeta =>
      const TaskConstMeta(
        debugName: "format_gps_dms",
        argNames: ["latitude", "longitude"],
      );

  @override
  String crateApiCaptureMetadataEditFormatGpsDmsWithAltitude(
      {required double latitude,
      required double longitude,
      double? altitudeM}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_f_64(latitude, serializer);
        sse_encode_f_64(longitude, serializer);
        sse_encode_opt_box_autoadd_f_64(altitudeM, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 85)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_String,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiCaptureMetadataEditFormatGpsDmsWithAltitudeConstMeta,
      argValues: [latitude, longitude, altitudeM],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiCaptureMetadataEditFormatGpsDmsWithAltitudeConstMeta =>
          const TaskConstMeta(
            debugName: "format_gps_dms_with_altitude",
            argNames: ["latitude", "longitude", "altitudeM"],
          );

  @override
  String crateApiCaptureMetadataEditFormatGpsIso6709(
      {required double latitude,
      required double longitude,
      double? altitudeM}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_f_64(latitude, serializer);
        sse_encode_f_64(longitude, serializer);
        sse_encode_opt_box_autoadd_f_64(altitudeM, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 86)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_String,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiCaptureMetadataEditFormatGpsIso6709ConstMeta,
      argValues: [latitude, longitude, altitudeM],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiCaptureMetadataEditFormatGpsIso6709ConstMeta =>
      const TaskConstMeta(
        debugName: "format_gps_iso6709",
        argNames: ["latitude", "longitude", "altitudeM"],
      );

  @override
  FilmRecipe crateApiGetActiveEngineRecipe() {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 87)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_film_recipe,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiGetActiveEngineRecipeConstMeta,
      argValues: [],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiGetActiveEngineRecipeConstMeta =>
      const TaskConstMeta(
        debugName: "get_active_engine_recipe",
        argNames: [],
      );

  @override
  FilmRecipe crateApiGetDefaultRecipe() {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 88)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_film_recipe,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiGetDefaultRecipeConstMeta,
      argValues: [],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiGetDefaultRecipeConstMeta => const TaskConstMeta(
        debugName: "get_default_recipe",
        argNames: [],
      );

  @override
  List<FilmStockPreset> crateApiGetFilmStockPresets() {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 89)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_list_film_stock_preset,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiGetFilmStockPresetsConstMeta,
      argValues: [],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiGetFilmStockPresetsConstMeta =>
      const TaskConstMeta(
        debugName: "get_film_stock_presets",
        argNames: [],
      );

  @override
  FilmStockPreset crateApiGetPresetById({required FilmStockId stockId}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_film_stock_id(stockId, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 90)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_film_stock_preset,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiGetPresetByIdConstMeta,
      argValues: [stockId],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiGetPresetByIdConstMeta => const TaskConstMeta(
        debugName: "get_preset_by_id",
        argNames: ["stockId"],
      );

  @override
  DevelopedPhotoResult crateApiDngPreviewSessionGradeDngPreviewSession(
      {required BigInt sessionId,
      required FilmRecipe recipe,
      FilmStockId? stockId,
      required int jpegQuality}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_u_64(sessionId, serializer);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
        sse_encode_u_8(jpegQuality, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 91)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_developed_photo_result,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiDngPreviewSessionGradeDngPreviewSessionConstMeta,
      argValues: [sessionId, recipe, stockId, jpegQuality],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiDngPreviewSessionGradeDngPreviewSessionConstMeta =>
      const TaskConstMeta(
        debugName: "grade_dng_preview_session",
        argNames: ["sessionId", "recipe", "stockId", "jpegQuality"],
      );

  @override
  DevelopedPhotoResult crateApiDngPreviewSessionGradeDngPreviewSessionWithLod(
      {required BigInt sessionId,
      required FilmRecipe recipe,
      FilmStockId? stockId,
      required int jpegQuality,
      required int scrubMaxLongEdge}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_u_64(sessionId, serializer);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
        sse_encode_u_8(jpegQuality, serializer);
        sse_encode_u_32(scrubMaxLongEdge, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 92)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_developed_photo_result,
        decodeErrorData: sse_decode_String,
      ),
      constMeta:
          kCrateApiDngPreviewSessionGradeDngPreviewSessionWithLodConstMeta,
      argValues: [sessionId, recipe, stockId, jpegQuality, scrubMaxLongEdge],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiDngPreviewSessionGradeDngPreviewSessionWithLodConstMeta =>
          const TaskConstMeta(
            debugName: "grade_dng_preview_session_with_lod",
            argNames: [
              "sessionId",
              "recipe",
              "stockId",
              "jpegQuality",
              "scrubMaxLongEdge"
            ],
          );

  @override
  FilmRecipe crateApiCaptureImportRecipeFromPhotoPath({required String path}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_String(path, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 93)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_film_recipe,
        decodeErrorData: sse_decode_capture_error,
      ),
      constMeta: kCrateApiCaptureImportRecipeFromPhotoPathConstMeta,
      argValues: [path],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiCaptureImportRecipeFromPhotoPathConstMeta =>
      const TaskConstMeta(
        debugName: "import_recipe_from_photo_path",
        argNames: ["path"],
      );

  @override
  Uint8List crateApiFramingAndLimitsInjectJpegBorderCommentForFrame(
      {required List<int> jpegBytes,
      required String stockName,
      required int rollNumber,
      required String dxFrameLabel}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(jpegBytes, serializer);
        sse_encode_String(stockName, serializer);
        sse_encode_u_32(rollNumber, serializer);
        sse_encode_String(dxFrameLabel, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 94)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_list_prim_u_8_strict,
        decodeErrorData: null,
      ),
      constMeta:
          kCrateApiFramingAndLimitsInjectJpegBorderCommentForFrameConstMeta,
      argValues: [jpegBytes, stockName, rollNumber, dxFrameLabel],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiFramingAndLimitsInjectJpegBorderCommentForFrameConstMeta =>
          const TaskConstMeta(
            debugName: "inject_jpeg_border_comment_for_frame",
            argNames: ["jpegBytes", "stockName", "rollNumber", "dxFrameLabel"],
          );

  @override
  EncodedImageHeaderInfo crateApiCaptureMetadataEditInspectEncodedImageHeader(
      {required List<int> photoBytes}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(photoBytes, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 95)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_encoded_image_header_info,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiCaptureMetadataEditInspectEncodedImageHeaderConstMeta,
      argValues: [photoBytes],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiCaptureMetadataEditInspectEncodedImageHeaderConstMeta =>
          const TaskConstMeta(
            debugName: "inspect_encoded_image_header",
            argNames: ["photoBytes"],
          );

  @override
  ParsedPhotoExifInfo crateApiCaptureMetadataEditInspectPhotoExif(
      {required List<int> photoBytes}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(photoBytes, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 96)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_parsed_photo_exif_info,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiCaptureMetadataEditInspectPhotoExifConstMeta,
      argValues: [photoBytes],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiCaptureMetadataEditInspectPhotoExifConstMeta =>
      const TaskConstMeta(
        debugName: "inspect_photo_exif",
        argNames: ["photoBytes"],
      );

  @override
  RawMetadataInfo crateApiInspectRawDngBytes({required List<int> dngBytes}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(dngBytes, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 97)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_raw_metadata_info,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiInspectRawDngBytesConstMeta,
      argValues: [dngBytes],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiInspectRawDngBytesConstMeta => const TaskConstMeta(
        debugName: "inspect_raw_dng_bytes",
        argNames: ["dngBytes"],
      );
}
