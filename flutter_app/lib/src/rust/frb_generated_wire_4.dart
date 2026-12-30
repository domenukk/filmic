// GENERATED PART FILE - DO NOT EDIT
// ignore_for_file: unused_import, unused_element, unnecessary_import, duplicate_ignore, invalid_use_of_internal_member, annotate_overrides, non_constant_identifier_names, curly_braces_in_flow_control_structures, prefer_const_literals_to_create_immutables, unused_field

part of 'frb_generated.dart';

abstract class RustLibApiImplWire4 extends RustLibApiImplWire3
    implements RustLibApi {
  RustLibApiImplWire4({
    required super.handler,
    required super.wire,
    required super.generalizedFrbRustBinding,
    required super.portManager,
  });

  @override
  List<FilmStockPreset> crateApiGetFilmStockPresets() {
    return handler.executeSync(
      SyncTask(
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
      ),
    );
  }

  TaskConstMeta get kCrateApiGetFilmStockPresetsConstMeta =>
      const TaskConstMeta(debugName: "get_film_stock_presets", argNames: []);

  @override
  FilmStockPreset crateApiGetPresetById({required FilmStockId stockId}) {
    return handler.executeSync(
      SyncTask(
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
      ),
    );
  }

  TaskConstMeta get kCrateApiGetPresetByIdConstMeta =>
      const TaskConstMeta(debugName: "get_preset_by_id", argNames: ["stockId"]);

  @override
  DevelopedPhotoResult crateApiDngPreviewSessionGradeDngPreviewSession({
    required BigInt sessionId,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    required int jpegQuality,
  }) {
    return handler.executeSync(
      SyncTask(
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
      ),
    );
  }

  TaskConstMeta get kCrateApiDngPreviewSessionGradeDngPreviewSessionConstMeta =>
      const TaskConstMeta(
        debugName: "grade_dng_preview_session",
        argNames: ["sessionId", "recipe", "stockId", "jpegQuality"],
      );

  @override
  DevelopedPhotoResult crateApiDngPreviewSessionGradeDngPreviewSessionWithLod({
    required BigInt sessionId,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    required int jpegQuality,
    required int scrubMaxLongEdge,
  }) {
    return handler.executeSync(
      SyncTask(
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
      ),
    );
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
          "scrubMaxLongEdge",
        ],
      );

  @override
  FilmRecipe crateApiCaptureImportRecipeFromPhotoPath({required String path}) {
    return handler.executeSync(
      SyncTask(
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
      ),
    );
  }

  TaskConstMeta get kCrateApiCaptureImportRecipeFromPhotoPathConstMeta =>
      const TaskConstMeta(
        debugName: "import_recipe_from_photo_path",
        argNames: ["path"],
      );

  @override
  Uint8List crateApiFramingAndLimitsInjectJpegBorderCommentForFrame({
    required List<int> jpegBytes,
    required String stockName,
    required int rollNumber,
    required String dxFrameLabel,
  }) {
    return handler.executeSync(
      SyncTask(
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
      ),
    );
  }

  TaskConstMeta
  get kCrateApiFramingAndLimitsInjectJpegBorderCommentForFrameConstMeta =>
      const TaskConstMeta(
        debugName: "inject_jpeg_border_comment_for_frame",
        argNames: ["jpegBytes", "stockName", "rollNumber", "dxFrameLabel"],
      );

  @override
  EncodedImageHeaderInfo crateApiCaptureMetadataEditInspectEncodedImageHeader({
    required List<int> photoBytes,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_list_prim_u_8_loose(photoBytes, serializer);
          return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 95)!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_encoded_image_header_info,
          decodeErrorData: null,
        ),
        constMeta:
            kCrateApiCaptureMetadataEditInspectEncodedImageHeaderConstMeta,
        argValues: [photoBytes],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiCaptureMetadataEditInspectEncodedImageHeaderConstMeta =>
      const TaskConstMeta(
        debugName: "inspect_encoded_image_header",
        argNames: ["photoBytes"],
      );

  @override
  ParsedPhotoExifInfo crateApiCaptureMetadataEditInspectPhotoExif({
    required List<int> photoBytes,
  }) {
    return handler.executeSync(
      SyncTask(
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
      ),
    );
  }

  TaskConstMeta get kCrateApiCaptureMetadataEditInspectPhotoExifConstMeta =>
      const TaskConstMeta(
        debugName: "inspect_photo_exif",
        argNames: ["photoBytes"],
      );

  @override
  RawMetadataInfo crateApiInspectRawDngBytes({required List<int> dngBytes}) {
    return handler.executeSync(
      SyncTask(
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
      ),
    );
  }

  TaskConstMeta get kCrateApiInspectRawDngBytesConstMeta => const TaskConstMeta(
    debugName: "inspect_raw_dng_bytes",
    argNames: ["dngBytes"],
  );

  @override
  FilmRecipe crateApiVideoLerpFilmRecipeWithEasing({
    required FilmRecipe from,
    required FilmRecipe to,
    required double t,
    required KeyframeEasing easing,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_box_autoadd_film_recipe(from, serializer);
          sse_encode_box_autoadd_film_recipe(to, serializer);
          sse_encode_f_32(t, serializer);
          sse_encode_keyframe_easing(easing, serializer);
          return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 98)!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_film_recipe,
          decodeErrorData: null,
        ),
        constMeta: kCrateApiVideoLerpFilmRecipeWithEasingConstMeta,
        argValues: [from, to, t, easing],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiVideoLerpFilmRecipeWithEasingConstMeta =>
      const TaskConstMeta(
        debugName: "lerp_film_recipe_with_easing",
        argNames: ["from", "to", "t", "easing"],
      );

  @override
  AfTrackingUpdate crateApiViewfinderLockAfSubjectTracker({
    required List<int> rgbBytes,
    required AfSubjectLockRequest request,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_list_prim_u_8_loose(rgbBytes, serializer);
          sse_encode_box_autoadd_af_subject_lock_request(request, serializer);
          return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 99)!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_af_tracking_update,
          decodeErrorData: null,
        ),
        constMeta: kCrateApiViewfinderLockAfSubjectTrackerConstMeta,
        argValues: [rgbBytes, request],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiViewfinderLockAfSubjectTrackerConstMeta =>
      const TaskConstMeta(
        debugName: "lock_af_subject_tracker",
        argNames: ["rgbBytes", "request"],
      );

  @override
  SensorRegion crateApiCaptureMapViewPointToSensor({
    required ViewPoint point,
    required ViewTransform transform,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_box_autoadd_view_point(point, serializer);
          sse_encode_box_autoadd_view_transform(transform, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 100,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_sensor_region,
          decodeErrorData: sse_decode_capture_error,
        ),
        constMeta: kCrateApiCaptureMapViewPointToSensorConstMeta,
        argValues: [point, transform],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiCaptureMapViewPointToSensorConstMeta =>
      const TaskConstMeta(
        debugName: "map_view_point_to_sensor",
        argNames: ["point", "transform"],
      );

  @override
  Future<DeliveredCaptureFile>
  crateApiCaptureMergeAndDevelopBurstDngFilesWithDelivery({
    required List<String> inputPaths,
    required String outputPhotoPath,
    String? outputDngPath,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    required CaptureFinishing finishing,
    required CaptureDeliveryOptions delivery,
  }) {
    return handler.executeNormal(
      NormalTask(
        callFfi: (port_) {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_list_String(inputPaths, serializer);
          sse_encode_String(outputPhotoPath, serializer);
          sse_encode_opt_String(outputDngPath, serializer);
          sse_encode_box_autoadd_film_recipe(recipe, serializer);
          sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
          sse_encode_box_autoadd_capture_finishing(finishing, serializer);
          sse_encode_box_autoadd_capture_delivery_options(delivery, serializer);
          pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 101,
            port: port_,
          );
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_delivered_capture_file,
          decodeErrorData: sse_decode_capture_error,
        ),
        constMeta:
            kCrateApiCaptureMergeAndDevelopBurstDngFilesWithDeliveryConstMeta,
        argValues: [
          inputPaths,
          outputPhotoPath,
          outputDngPath,
          recipe,
          stockId,
          finishing,
          delivery,
        ],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiCaptureMergeAndDevelopBurstDngFilesWithDeliveryConstMeta =>
      const TaskConstMeta(
        debugName: "merge_and_develop_burst_dng_files_with_delivery",
        argNames: [
          "inputPaths",
          "outputPhotoPath",
          "outputDngPath",
          "recipe",
          "stockId",
          "finishing",
          "delivery",
        ],
      );

  @override
  DevelopedPhotoResult crateApiMergeAndDevelopBurstRaw({
    required List<Uint8List> frames,
    required int width,
    required int height,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    required int jpegQuality,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_list_list_prim_u_8_strict(frames, serializer);
          sse_encode_u_32(width, serializer);
          sse_encode_u_32(height, serializer);
          sse_encode_box_autoadd_film_recipe(recipe, serializer);
          sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
          sse_encode_u_8(jpegQuality, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 102,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_developed_photo_result,
          decodeErrorData: sse_decode_String,
        ),
        constMeta: kCrateApiMergeAndDevelopBurstRawConstMeta,
        argValues: [frames, width, height, recipe, stockId, jpegQuality],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiMergeAndDevelopBurstRawConstMeta =>
      const TaskConstMeta(
        debugName: "merge_and_develop_burst_raw",
        argNames: [
          "frames",
          "width",
          "height",
          "recipe",
          "stockId",
          "jpegQuality",
        ],
      );

  @override
  DevelopedPhotoResult crateApiMergeAndDevelopBurstRawWithFormat({
    required List<Uint8List> frames,
    required int width,
    required int height,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    required PhotoDeliveryFormat format,
    required int quality,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_list_list_prim_u_8_strict(frames, serializer);
          sse_encode_u_32(width, serializer);
          sse_encode_u_32(height, serializer);
          sse_encode_box_autoadd_film_recipe(recipe, serializer);
          sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
          sse_encode_photo_delivery_format(format, serializer);
          sse_encode_u_8(quality, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 103,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_developed_photo_result,
          decodeErrorData: sse_decode_String,
        ),
        constMeta: kCrateApiMergeAndDevelopBurstRawWithFormatConstMeta,
        argValues: [frames, width, height, recipe, stockId, format, quality],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiMergeAndDevelopBurstRawWithFormatConstMeta =>
      const TaskConstMeta(
        debugName: "merge_and_develop_burst_raw_with_format",
        argNames: [
          "frames",
          "width",
          "height",
          "recipe",
          "stockId",
          "format",
          "quality",
        ],
      );

  @override
  FilmRecipe crateApiSsotRecipeEditDocApiMergeRecipesSelective({
    required FilmRecipe target,
    required FilmRecipe source,
    required List<RecipeCopyCategory> categories,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_box_autoadd_film_recipe(target, serializer);
          sse_encode_box_autoadd_film_recipe(source, serializer);
          sse_encode_list_recipe_copy_category(categories, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 104,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_film_recipe,
          decodeErrorData: null,
        ),
        constMeta: kCrateApiSsotRecipeEditDocApiMergeRecipesSelectiveConstMeta,
        argValues: [target, source, categories],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiSsotRecipeEditDocApiMergeRecipesSelectiveConstMeta =>
      const TaskConstMeta(
        debugName: "merge_recipes_selective",
        argNames: ["target", "source", "categories"],
      );

  @override
  BoundedExposureResult crateApiFramingAndLimitsMeteredBenchAutoExposure({
    required SyntheticScenePreset scene,
    required double exposureBiasEv,
    required double focalLengthMm,
    required AutoExposureLimits limits,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_synthetic_scene_preset(scene, serializer);
          sse_encode_f_32(exposureBiasEv, serializer);
          sse_encode_f_32(focalLengthMm, serializer);
          sse_encode_box_autoadd_auto_exposure_limits(limits, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 105,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_bounded_exposure_result,
          decodeErrorData: null,
        ),
        constMeta: kCrateApiFramingAndLimitsMeteredBenchAutoExposureConstMeta,
        argValues: [scene, exposureBiasEv, focalLengthMm, limits],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiFramingAndLimitsMeteredBenchAutoExposureConstMeta =>
      const TaskConstMeta(
        debugName: "metered_bench_auto_exposure",
        argNames: ["scene", "exposureBiasEv", "focalLengthMm", "limits"],
      );

  @override
  double crateApiFramingAndLimitsMultiExposureEvOffset({
    required int frameCount,
    required bool autoEv,
    required MultiExposureBlendMode blendMode,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_u_32(frameCount, serializer);
          sse_encode_bool(autoEv, serializer);
          sse_encode_multi_exposure_blend_mode(blendMode, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 106,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_f_64,
          decodeErrorData: null,
        ),
        constMeta: kCrateApiFramingAndLimitsMultiExposureEvOffsetConstMeta,
        argValues: [frameCount, autoEv, blendMode],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiFramingAndLimitsMultiExposureEvOffsetConstMeta =>
      const TaskConstMeta(
        debugName: "multi_exposure_ev_offset",
        argNames: ["frameCount", "autoEv", "blendMode"],
      );

  @override
  double crateApiVideoNextVideoGrainSeed({
    required BigInt baseSeed,
    required BigInt frameIndex,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_u_64(baseSeed, serializer);
          sse_encode_u_64(frameIndex, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 107,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_f_32,
          decodeErrorData: null,
        ),
        constMeta: kCrateApiVideoNextVideoGrainSeedConstMeta,
        argValues: [baseSeed, frameIndex],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiVideoNextVideoGrainSeedConstMeta =>
      const TaskConstMeta(
        debugName: "next_video_grain_seed",
        argNames: ["baseSeed", "frameIndex"],
      );

  @override
  DngPreviewSessionInfo crateApiDngPreviewSessionOpenDngPreviewSession({
    required List<int> dngBytes,
    required int maxLongEdge,
    required FilmRecipe recipe,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_list_prim_u_8_loose(dngBytes, serializer);
          sse_encode_u_32(maxLongEdge, serializer);
          sse_encode_box_autoadd_film_recipe(recipe, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 108,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_dng_preview_session_info,
          decodeErrorData: sse_decode_String,
        ),
        constMeta: kCrateApiDngPreviewSessionOpenDngPreviewSessionConstMeta,
        argValues: [dngBytes, maxLongEdge, recipe],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiDngPreviewSessionOpenDngPreviewSessionConstMeta =>
      const TaskConstMeta(
        debugName: "open_dng_preview_session",
        argNames: ["dngBytes", "maxLongEdge", "recipe"],
      );

  @override
  CustomLutSummary crateApiParseCustomCubeLut({required String cubeText}) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_String(cubeText, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 109,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_custom_lut_summary,
          decodeErrorData: sse_decode_String,
        ),
        constMeta: kCrateApiParseCustomCubeLutConstMeta,
        argValues: [cubeText],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiParseCustomCubeLutConstMeta => const TaskConstMeta(
    debugName: "parse_custom_cube_lut",
    argNames: ["cubeText"],
  );

  @override
  FrbRecipeModifier crateApiSsotRecipeEditDocApiParseModifierCliSpec({
    required String spec,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_String(spec, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 110,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_frb_recipe_modifier,
          decodeErrorData: sse_decode_String,
        ),
        constMeta: kCrateApiSsotRecipeEditDocApiParseModifierCliSpecConstMeta,
        argValues: [spec],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiSsotRecipeEditDocApiParseModifierCliSpecConstMeta =>
      const TaskConstMeta(
        debugName: "parse_modifier_cli_spec",
        argNames: ["spec"],
      );

  @override
  CaptureTimestamp? crateApiCaptureMetadataEditParseUserCaptureTimestamp({
    required String input,
    required int defaultUtcOffsetMinutes,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_String(input, serializer);
          sse_encode_i_16(defaultUtcOffsetMinutes, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 111,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_opt_box_autoadd_capture_timestamp,
          decodeErrorData: null,
        ),
        constMeta:
            kCrateApiCaptureMetadataEditParseUserCaptureTimestampConstMeta,
        argValues: [input, defaultUtcOffsetMinutes],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiCaptureMetadataEditParseUserCaptureTimestampConstMeta =>
      const TaskConstMeta(
        debugName: "parse_user_capture_timestamp",
        argNames: ["input", "defaultUtcOffsetMinutes"],
      );

  @override
  GpsCoordinates? crateApiCaptureMetadataEditParseUserGpsCoordinates({
    required String input,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_String(input, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 112,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_opt_box_autoadd_gps_coordinates,
          decodeErrorData: null,
        ),
        constMeta: kCrateApiCaptureMetadataEditParseUserGpsCoordinatesConstMeta,
        argValues: [input],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiCaptureMetadataEditParseUserGpsCoordinatesConstMeta =>
      const TaskConstMeta(
        debugName: "parse_user_gps_coordinates",
        argNames: ["input"],
      );

  @override
  List<FrbWindowsCameraDevice> crateApiParseWindowsCameraDeviceList({
    required String output,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_String(output, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 113,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_list_frb_windows_camera_device,
          decodeErrorData: null,
        ),
        constMeta: kCrateApiParseWindowsCameraDeviceListConstMeta,
        argValues: [output],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiParseWindowsCameraDeviceListConstMeta =>
      const TaskConstMeta(
        debugName: "parse_windows_camera_device_list",
        argNames: ["output"],
      );

  @override
  List<FrbWindowsCameraFormat> crateApiParseWindowsCameraFormatOptions({
    required String output,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_String(output, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 114,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_list_frb_windows_camera_format,
          decodeErrorData: null,
        ),
        constMeta: kCrateApiParseWindowsCameraFormatOptionsConstMeta,
        argValues: [output],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiParseWindowsCameraFormatOptionsConstMeta =>
      const TaskConstMeta(
        debugName: "parse_windows_camera_format_options",
        argNames: ["output"],
      );

  @override
  List<FrbWindowsCameraDevice> crateApiParseWindowsPnpCameraList({
    required String output,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_String(output, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 115,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_list_frb_windows_camera_device,
          decodeErrorData: null,
        ),
        constMeta: kCrateApiParseWindowsPnpCameraListConstMeta,
        argValues: [output],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiParseWindowsPnpCameraListConstMeta =>
      const TaskConstMeta(
        debugName: "parse_windows_pnp_camera_list",
        argNames: ["output"],
      );

  @override
  FinishingPlan crateApiCapturePlanCaptureFraming({
    required int sensorWidth,
    required int sensorHeight,
    required CaptureFinishing finishing,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_u_32(sensorWidth, serializer);
          sse_encode_u_32(sensorHeight, serializer);
          sse_encode_box_autoadd_capture_finishing(finishing, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 116,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_finishing_plan,
          decodeErrorData: sse_decode_capture_error,
        ),
        constMeta: kCrateApiCapturePlanCaptureFramingConstMeta,
        argValues: [sensorWidth, sensorHeight, finishing],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiCapturePlanCaptureFramingConstMeta =>
      const TaskConstMeta(
        debugName: "plan_capture_framing",
        argNames: ["sensorWidth", "sensorHeight", "finishing"],
      );
}
