// GENERATED PART FILE - DO NOT EDIT
// ignore_for_file: unused_import, unused_element, unnecessary_import, duplicate_ignore, invalid_use_of_internal_member, annotate_overrides, non_constant_identifier_names, curly_braces_in_flow_control_structures, prefer_const_literals_to_create_immutables, unused_field

part of 'frb_generated.dart';

abstract class RustLibApiImplWire extends RustLibApiImplSseEncode implements RustLibApi {
  RustLibApiImplWire({
    required super.handler,
    required super.wire,
    required super.generalizedFrbRustBinding,
    required super.portManager,
  });
  @override
  FilmRecipe crateApiCaptureImportRecipeFromPhotoPath({required String path}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_String(path, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 25)!;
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
  RawMetadataInfo crateApiInspectRawDngBytes({required List<int> dngBytes}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(dngBytes, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 26)!;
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

  @override
  SensorRegion crateApiCaptureMapViewPointToSensor(
      {required ViewPoint point, required ViewTransform transform}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_view_point(point, serializer);
        sse_encode_box_autoadd_view_transform(transform, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 27)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_sensor_region,
        decodeErrorData: sse_decode_capture_error,
      ),
      constMeta: kCrateApiCaptureMapViewPointToSensorConstMeta,
      argValues: [point, transform],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiCaptureMapViewPointToSensorConstMeta =>
      const TaskConstMeta(
        debugName: "map_view_point_to_sensor",
        argNames: ["point", "transform"],
      );

  @override
  Future<DevelopedCaptureFile> crateApiCaptureMergeAndDevelopBurstDngFiles(
      {required List<String> inputPaths,
      required String outputJpegPath,
      String? outputDngPath,
      required FilmRecipe recipe,
      FilmStockId? stockId,
      required CaptureFinishing finishing,
      required int jpegQuality}) {
    return handler.executeNormal(NormalTask(
      callFfi: (port_) {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_String(inputPaths, serializer);
        sse_encode_String(outputJpegPath, serializer);
        sse_encode_opt_String(outputDngPath, serializer);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
        sse_encode_box_autoadd_capture_finishing(finishing, serializer);
        sse_encode_u_8(jpegQuality, serializer);
        pdeCallFfi(generalizedFrbRustBinding, serializer,
            funcId: 28, port: port_);
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_developed_capture_file,
        decodeErrorData: sse_decode_capture_error,
      ),
      constMeta: kCrateApiCaptureMergeAndDevelopBurstDngFilesConstMeta,
      argValues: [
        inputPaths,
        outputJpegPath,
        outputDngPath,
        recipe,
        stockId,
        finishing,
        jpegQuality
      ],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiCaptureMergeAndDevelopBurstDngFilesConstMeta =>
      const TaskConstMeta(
        debugName: "merge_and_develop_burst_dng_files",
        argNames: [
          "inputPaths",
          "outputJpegPath",
          "outputDngPath",
          "recipe",
          "stockId",
          "finishing",
          "jpegQuality"
        ],
      );

  @override
  DevelopedPhotoResult crateApiMergeAndDevelopBurstRaw(
      {required List<Uint8List> frames,
      required int width,
      required int height,
      required FilmRecipe recipe,
      FilmStockId? stockId,
      required int jpegQuality}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_list_prim_u_8_strict(frames, serializer);
        sse_encode_u_32(width, serializer);
        sse_encode_u_32(height, serializer);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
        sse_encode_u_8(jpegQuality, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 29)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_developed_photo_result,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiMergeAndDevelopBurstRawConstMeta,
      argValues: [frames, width, height, recipe, stockId, jpegQuality],
      apiImpl: this,
    ));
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
          "jpegQuality"
        ],
      );

  @override
  CustomLutSummary crateApiParseCustomCubeLut({required String cubeText}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_String(cubeText, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 30)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_custom_lut_summary,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiParseCustomCubeLutConstMeta,
      argValues: [cubeText],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiParseCustomCubeLutConstMeta => const TaskConstMeta(
        debugName: "parse_custom_cube_lut",
        argNames: ["cubeText"],
      );

  @override
  FinishingPlan crateApiCapturePlanCaptureFraming(
      {required int sensorWidth,
      required int sensorHeight,
      required CaptureFinishing finishing}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_u_32(sensorWidth, serializer);
        sse_encode_u_32(sensorHeight, serializer);
        sse_encode_box_autoadd_capture_finishing(finishing, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 31)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_finishing_plan,
        decodeErrorData: sse_decode_capture_error,
      ),
      constMeta: kCrateApiCapturePlanCaptureFramingConstMeta,
      argValues: [sensorWidth, sensorHeight, finishing],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiCapturePlanCaptureFramingConstMeta =>
      const TaskConstMeta(
        debugName: "plan_capture_framing",
        argNames: ["sensorWidth", "sensorHeight", "finishing"],
      );

  @override
  LiveViewfinderFrame crateApiRenderLiveViewfinderFrame(
      {required SyntheticScenePreset scene,
      required int width,
      required int height,
      required FilmRecipe recipe,
      FilmStockId? stockId,
      required int iso,
      required double shutterSpeedS,
      required double focusDistanceM,
      required double timeSec,
      required bool useBayerRawPipeline}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_synthetic_scene_preset(scene, serializer);
        sse_encode_u_32(width, serializer);
        sse_encode_u_32(height, serializer);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
        sse_encode_u_32(iso, serializer);
        sse_encode_f_32(shutterSpeedS, serializer);
        sse_encode_f_32(focusDistanceM, serializer);
        sse_encode_f_32(timeSec, serializer);
        sse_encode_bool(useBayerRawPipeline, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 32)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_live_viewfinder_frame,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiRenderLiveViewfinderFrameConstMeta,
      argValues: [
        scene,
        width,
        height,
        recipe,
        stockId,
        iso,
        shutterSpeedS,
        focusDistanceM,
        timeSec,
        useBayerRawPipeline
      ],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiRenderLiveViewfinderFrameConstMeta =>
      const TaskConstMeta(
        debugName: "render_live_viewfinder_frame",
        argNames: [
          "scene",
          "width",
          "height",
          "recipe",
          "stockId",
          "iso",
          "shutterSpeedS",
          "focusDistanceM",
          "timeSec",
          "useBayerRawPipeline"
        ],
      );

  @override
  CaptureOrientation crateApiCaptureResolveCaptureOrientation(
      {required GravityVector gravity, required CaptureOrientation previous}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_gravity_vector(gravity, serializer);
        sse_encode_capture_orientation(previous, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 33)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_capture_orientation,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiCaptureResolveCaptureOrientationConstMeta,
      argValues: [gravity, previous],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiCaptureResolveCaptureOrientationConstMeta =>
      const TaskConstMeta(
        debugName: "resolve_capture_orientation",
        argNames: ["gravity", "previous"],
      );

  @override
  LensRoute? crateApiCaptureRouteLens(
      {required double targetFocalMm, required List<PhysicalCamera> cameras}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_f_32(targetFocalMm, serializer);
        sse_encode_list_physical_camera(cameras, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 34)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_opt_box_autoadd_lens_route,
        decodeErrorData: sse_decode_capture_error,
      ),
      constMeta: kCrateApiCaptureRouteLensConstMeta,
      argValues: [targetFocalMm, cameras],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiCaptureRouteLensConstMeta => const TaskConstMeta(
        debugName: "route_lens",
        argNames: ["targetFocalMm", "cameras"],
      );

  @override
  FilmRecipe crateApiSanitizeRecipe({required FilmRecipe recipe}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 35)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_film_recipe,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiSanitizeRecipeConstMeta,
      argValues: [recipe],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiSanitizeRecipeConstMeta => const TaskConstMeta(
        debugName: "sanitize_recipe",
        argNames: ["recipe"],
      );

  @override
  String crateApiSerializeRecipeToJson({required FilmRecipe recipe}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 36)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_String,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiSerializeRecipeToJsonConstMeta,
      argValues: [recipe],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiSerializeRecipeToJsonConstMeta =>
      const TaskConstMeta(
        debugName: "serialize_recipe_to_json",
        argNames: ["recipe"],
      );

  @override
  FilmRecipe crateApiSetActiveEngineRecipe({required FilmRecipe recipe}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 37)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_film_recipe,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiSetActiveEngineRecipeConstMeta,
      argValues: [recipe],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiSetActiveEngineRecipeConstMeta =>
      const TaskConstMeta(
        debugName: "set_active_engine_recipe",
        argNames: ["recipe"],
      );

  @override
  Uint8List crateApiVideoDevelopLogVideoFrame({
    required Uint16List logFrame10Bit,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required HardwareLogSource source,
  }) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_16_strict(logFrame10Bit, serializer);
        sse_encode_u_32(width, serializer);
        sse_encode_u_32(height, serializer);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_hardware_log_source(source, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 38)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_list_prim_u_8_strict,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiVideoDevelopLogVideoFrameConstMeta,
      argValues: [logFrame10Bit, width, height, recipe, source],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiVideoDevelopLogVideoFrameConstMeta =>
      const TaskConstMeta(
        debugName: "develop_log_video_frame",
        argNames: ["log_frame_10bit", "width", "height", "recipe", "source"],
      );
}
