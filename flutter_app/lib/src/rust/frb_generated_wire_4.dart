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
  FilmRecipe crateApiVideoLerpFilmRecipeWithEasing(
      {required FilmRecipe from,
      required FilmRecipe to,
      required double t,
      required KeyframeEasing easing}) {
    return handler.executeSync(SyncTask(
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
    ));
  }

  TaskConstMeta get kCrateApiVideoLerpFilmRecipeWithEasingConstMeta =>
      const TaskConstMeta(
        debugName: "lerp_film_recipe_with_easing",
        argNames: ["from", "to", "t", "easing"],
      );

  @override
  AfTrackingUpdate crateApiViewfinderLockAfSubjectTracker(
      {required List<int> rgbBytes, required AfSubjectLockRequest request}) {
    return handler.executeSync(SyncTask(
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
    ));
  }

  TaskConstMeta get kCrateApiViewfinderLockAfSubjectTrackerConstMeta =>
      const TaskConstMeta(
        debugName: "lock_af_subject_tracker",
        argNames: ["rgbBytes", "request"],
      );

  @override
  SensorRegion crateApiCaptureMapViewPointToSensor(
      {required ViewPoint point, required ViewTransform transform}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_view_point(point, serializer);
        sse_encode_box_autoadd_view_transform(transform, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 100)!;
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
  Future<DeliveredCaptureFile>
      crateApiCaptureMergeAndDevelopBurstDngFilesWithDelivery(
          {required List<String> inputPaths,
          required String outputPhotoPath,
          String? outputDngPath,
          required FilmRecipe recipe,
          FilmStockId? stockId,
          required CaptureFinishing finishing,
          required CaptureDeliveryOptions delivery}) {
    return handler.executeNormal(NormalTask(
      callFfi: (port_) {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_String(inputPaths, serializer);
        sse_encode_String(outputPhotoPath, serializer);
        sse_encode_opt_String(outputDngPath, serializer);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
        sse_encode_box_autoadd_capture_finishing(finishing, serializer);
        sse_encode_box_autoadd_capture_delivery_options(delivery, serializer);
        pdeCallFfi(generalizedFrbRustBinding, serializer,
            funcId: 101, port: port_);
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
        delivery
      ],
      apiImpl: this,
    ));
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
              "delivery"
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
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 102)!;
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
  DevelopedPhotoResult crateApiMergeAndDevelopBurstRawWithFormat(
      {required List<Uint8List> frames,
      required int width,
      required int height,
      required FilmRecipe recipe,
      FilmStockId? stockId,
      required PhotoDeliveryFormat format,
      required int quality}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_list_prim_u_8_strict(frames, serializer);
        sse_encode_u_32(width, serializer);
        sse_encode_u_32(height, serializer);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
        sse_encode_photo_delivery_format(format, serializer);
        sse_encode_u_8(quality, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 103)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_developed_photo_result,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiMergeAndDevelopBurstRawWithFormatConstMeta,
      argValues: [frames, width, height, recipe, stockId, format, quality],
      apiImpl: this,
    ));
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
          "quality"
        ],
      );

  @override
  FilmRecipe crateApiSsotRecipeEditDocApiMergeRecipesSelective(
      {required FilmRecipe target,
      required FilmRecipe source,
      required List<RecipeCopyCategory> categories}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_film_recipe(target, serializer);
        sse_encode_box_autoadd_film_recipe(source, serializer);
        sse_encode_list_recipe_copy_category(categories, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 104)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_film_recipe,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiSsotRecipeEditDocApiMergeRecipesSelectiveConstMeta,
      argValues: [target, source, categories],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiSsotRecipeEditDocApiMergeRecipesSelectiveConstMeta =>
          const TaskConstMeta(
            debugName: "merge_recipes_selective",
            argNames: ["target", "source", "categories"],
          );

  @override
  BoundedExposureResult crateApiFramingAndLimitsMeteredBenchAutoExposure(
      {required SyntheticScenePreset scene,
      required double exposureBiasEv,
      required double focalLengthMm,
      required AutoExposureLimits limits}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_synthetic_scene_preset(scene, serializer);
        sse_encode_f_32(exposureBiasEv, serializer);
        sse_encode_f_32(focalLengthMm, serializer);
        sse_encode_box_autoadd_auto_exposure_limits(limits, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 105)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_bounded_exposure_result,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiFramingAndLimitsMeteredBenchAutoExposureConstMeta,
      argValues: [scene, exposureBiasEv, focalLengthMm, limits],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiFramingAndLimitsMeteredBenchAutoExposureConstMeta =>
          const TaskConstMeta(
            debugName: "metered_bench_auto_exposure",
            argNames: ["scene", "exposureBiasEv", "focalLengthMm", "limits"],
          );

  @override
  double crateApiFramingAndLimitsMultiExposureEvOffset(
      {required int frameCount,
      required bool autoEv,
      required MultiExposureBlendMode blendMode}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_u_32(frameCount, serializer);
        sse_encode_bool(autoEv, serializer);
        sse_encode_multi_exposure_blend_mode(blendMode, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 106)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_f_64,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiFramingAndLimitsMultiExposureEvOffsetConstMeta,
      argValues: [frameCount, autoEv, blendMode],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiFramingAndLimitsMultiExposureEvOffsetConstMeta =>
      const TaskConstMeta(
        debugName: "multi_exposure_ev_offset",
        argNames: ["frameCount", "autoEv", "blendMode"],
      );

  @override
  double crateApiVideoNextVideoGrainSeed(
      {required BigInt baseSeed, required BigInt frameIndex}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_u_64(baseSeed, serializer);
        sse_encode_u_64(frameIndex, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 107)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_f_32,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiVideoNextVideoGrainSeedConstMeta,
      argValues: [baseSeed, frameIndex],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiVideoNextVideoGrainSeedConstMeta =>
      const TaskConstMeta(
        debugName: "next_video_grain_seed",
        argNames: ["baseSeed", "frameIndex"],
      );

  @override
  DngPreviewSessionInfo crateApiDngPreviewSessionOpenDngPreviewSession(
      {required List<int> dngBytes,
      required int maxLongEdge,
      required FilmRecipe recipe}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(dngBytes, serializer);
        sse_encode_u_32(maxLongEdge, serializer);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 108)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_dng_preview_session_info,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiDngPreviewSessionOpenDngPreviewSessionConstMeta,
      argValues: [dngBytes, maxLongEdge, recipe],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiDngPreviewSessionOpenDngPreviewSessionConstMeta =>
      const TaskConstMeta(
        debugName: "open_dng_preview_session",
        argNames: ["dngBytes", "maxLongEdge", "recipe"],
      );

  @override
  CustomLutSummary crateApiParseCustomCubeLut({required String cubeText}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_String(cubeText, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 109)!;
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
  FrbRecipeModifier crateApiSsotRecipeEditDocApiParseModifierCliSpec(
      {required String spec}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_String(spec, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 110)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_frb_recipe_modifier,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiSsotRecipeEditDocApiParseModifierCliSpecConstMeta,
      argValues: [spec],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiSsotRecipeEditDocApiParseModifierCliSpecConstMeta =>
          const TaskConstMeta(
            debugName: "parse_modifier_cli_spec",
            argNames: ["spec"],
          );

  @override
  CaptureTimestamp? crateApiCaptureMetadataEditParseUserCaptureTimestamp(
      {required String input, required int defaultUtcOffsetMinutes}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_String(input, serializer);
        sse_encode_i_16(defaultUtcOffsetMinutes, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 111)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_opt_box_autoadd_capture_timestamp,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiCaptureMetadataEditParseUserCaptureTimestampConstMeta,
      argValues: [input, defaultUtcOffsetMinutes],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiCaptureMetadataEditParseUserCaptureTimestampConstMeta =>
          const TaskConstMeta(
            debugName: "parse_user_capture_timestamp",
            argNames: ["input", "defaultUtcOffsetMinutes"],
          );

  @override
  GpsCoordinates? crateApiCaptureMetadataEditParseUserGpsCoordinates(
      {required String input}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_String(input, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 112)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_opt_box_autoadd_gps_coordinates,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiCaptureMetadataEditParseUserGpsCoordinatesConstMeta,
      argValues: [input],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiCaptureMetadataEditParseUserGpsCoordinatesConstMeta =>
          const TaskConstMeta(
            debugName: "parse_user_gps_coordinates",
            argNames: ["input"],
          );

  @override
  List<FrbWindowsCameraDevice> crateApiParseWindowsCameraDeviceList(
      {required String output}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_String(output, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 113)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_list_frb_windows_camera_device,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiParseWindowsCameraDeviceListConstMeta,
      argValues: [output],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiParseWindowsCameraDeviceListConstMeta =>
      const TaskConstMeta(
        debugName: "parse_windows_camera_device_list",
        argNames: ["output"],
      );

  @override
  List<FrbWindowsCameraFormat> crateApiParseWindowsCameraFormatOptions(
      {required String output}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_String(output, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 114)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_list_frb_windows_camera_format,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiParseWindowsCameraFormatOptionsConstMeta,
      argValues: [output],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiParseWindowsCameraFormatOptionsConstMeta =>
      const TaskConstMeta(
        debugName: "parse_windows_camera_format_options",
        argNames: ["output"],
      );

  @override
  List<FrbWindowsCameraDevice> crateApiParseWindowsPnpCameraList(
      {required String output}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_String(output, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 115)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_list_frb_windows_camera_device,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiParseWindowsPnpCameraListConstMeta,
      argValues: [output],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiParseWindowsPnpCameraListConstMeta =>
      const TaskConstMeta(
        debugName: "parse_windows_pnp_camera_list",
        argNames: ["output"],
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
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 116)!;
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
  List<LensRoute> crateApiCapturePlanFocalStops(
      {required List<PhysicalCamera> cameras}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_physical_camera(cameras, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 117)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_list_lens_route,
        decodeErrorData: sse_decode_capture_error,
      ),
      constMeta: kCrateApiCapturePlanFocalStopsConstMeta,
      argValues: [cameras],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiCapturePlanFocalStopsConstMeta =>
      const TaskConstMeta(
        debugName: "plan_focal_stops",
        argNames: ["cameras"],
      );

  @override
  String crateApiQrAndCardsPreferredRecipeShareUrl(
      {required FilmRecipe recipe, String? webBaseUrl}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_opt_String(webBaseUrl, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 118)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_String,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiQrAndCardsPreferredRecipeShareUrlConstMeta,
      argValues: [recipe, webBaseUrl],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiQrAndCardsPreferredRecipeShareUrlConstMeta =>
      const TaskConstMeta(
        debugName: "preferred_recipe_share_url",
        argNames: ["recipe", "webBaseUrl"],
      );

  @override
  Uint8List crateApiCaptureMetadataEditReStampDngMetadata(
      {required List<int> dngBytes,
      required FilmRecipe recipe,
      FilmStockId? stockId,
      GpsCoordinates? gps,
      String? userCaption}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(dngBytes, serializer);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
        sse_encode_opt_box_autoadd_gps_coordinates(gps, serializer);
        sse_encode_opt_String(userCaption, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 119)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_list_prim_u_8_strict,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiCaptureMetadataEditReStampDngMetadataConstMeta,
      argValues: [dngBytes, recipe, stockId, gps, userCaption],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiCaptureMetadataEditReStampDngMetadataConstMeta =>
      const TaskConstMeta(
        debugName: "re_stamp_dng_metadata",
        argNames: ["dngBytes", "recipe", "stockId", "gps", "userCaption"],
      );

  @override
  Uint8List crateApiCaptureMetadataEditReStampDngMetadataWithTimestamp(
      {required List<int> dngBytes,
      required FilmRecipe recipe,
      FilmStockId? stockId,
      GpsCoordinates? gps,
      String? userCaption,
      CaptureTimestamp? captureTimestamp}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(dngBytes, serializer);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
        sse_encode_opt_box_autoadd_gps_coordinates(gps, serializer);
        sse_encode_opt_String(userCaption, serializer);
        sse_encode_opt_box_autoadd_capture_timestamp(
            captureTimestamp, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 120)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_list_prim_u_8_strict,
        decodeErrorData: sse_decode_String,
      ),
      constMeta:
          kCrateApiCaptureMetadataEditReStampDngMetadataWithTimestampConstMeta,
      argValues: [
        dngBytes,
        recipe,
        stockId,
        gps,
        userCaption,
        captureTimestamp
      ],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiCaptureMetadataEditReStampDngMetadataWithTimestampConstMeta =>
          const TaskConstMeta(
            debugName: "re_stamp_dng_metadata_with_timestamp",
            argNames: [
              "dngBytes",
              "recipe",
              "stockId",
              "gps",
              "userCaption",
              "captureTimestamp"
            ],
          );

  @override
  Uint8List crateApiCaptureMetadataEditReStampEncodedPhotoMetadata(
      {required List<int> encodedBytes,
      required PhotoMetadataRestampRequest request}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(encodedBytes, serializer);
        sse_encode_box_autoadd_photo_metadata_restamp_request(
            request, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 121)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_list_prim_u_8_strict,
        decodeErrorData: sse_decode_String,
      ),
      constMeta:
          kCrateApiCaptureMetadataEditReStampEncodedPhotoMetadataConstMeta,
      argValues: [encodedBytes, request],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiCaptureMetadataEditReStampEncodedPhotoMetadataConstMeta =>
          const TaskConstMeta(
            debugName: "re_stamp_encoded_photo_metadata",
            argNames: ["encodedBytes", "request"],
          );

  @override
  FrbPhotoEditDocument crateApiSsotRecipeEditDocApiRemoveDocumentModifier(
      {required FrbPhotoEditDocument doc,
      required BigInt id,
      required bool isStockLocked}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_frb_photo_edit_document(doc, serializer);
        sse_encode_u_64(id, serializer);
        sse_encode_bool(isStockLocked, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 122)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_frb_photo_edit_document,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiSsotRecipeEditDocApiRemoveDocumentModifierConstMeta,
      argValues: [doc, id, isStockLocked],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiSsotRecipeEditDocApiRemoveDocumentModifierConstMeta =>
          const TaskConstMeta(
            debugName: "remove_document_modifier",
            argNames: ["doc", "id", "isStockLocked"],
          );

  @override
  LoupeRoiCropResult crateApiLoupeRoiRenderDngFullResRoiCropBmp(
      {required List<int> dngBytes,
      required FilmRecipe recipe,
      FilmStockId? stockId,
      required double normX,
      required double normY,
      required int outWidth,
      required int outHeight}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(dngBytes, serializer);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
        sse_encode_f_32(normX, serializer);
        sse_encode_f_32(normY, serializer);
        sse_encode_u_32(outWidth, serializer);
        sse_encode_u_32(outHeight, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 123)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_loupe_roi_crop_result,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiLoupeRoiRenderDngFullResRoiCropBmpConstMeta,
      argValues: [dngBytes, recipe, stockId, normX, normY, outWidth, outHeight],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiLoupeRoiRenderDngFullResRoiCropBmpConstMeta =>
      const TaskConstMeta(
        debugName: "render_dng_full_res_roi_crop_bmp",
        argNames: [
          "dngBytes",
          "recipe",
          "stockId",
          "normX",
          "normY",
          "outWidth",
          "outHeight"
        ],
      );

  @override
  LoupeRoiCropResult crateApiLoupeRoiRenderEncodedPhotoRoiCropBmp(
      {required List<int> encodedBytes,
      required double normX,
      required double normY,
      required int outWidth,
      required int outHeight}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(encodedBytes, serializer);
        sse_encode_f_32(normX, serializer);
        sse_encode_f_32(normY, serializer);
        sse_encode_u_32(outWidth, serializer);
        sse_encode_u_32(outHeight, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 124)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_loupe_roi_crop_result,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiLoupeRoiRenderEncodedPhotoRoiCropBmpConstMeta,
      argValues: [encodedBytes, normX, normY, outWidth, outHeight],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiLoupeRoiRenderEncodedPhotoRoiCropBmpConstMeta =>
      const TaskConstMeta(
        debugName: "render_encoded_photo_roi_crop_bmp",
        argNames: ["encodedBytes", "normX", "normY", "outWidth", "outHeight"],
      );

  @override
  Uint8List crateApiFramingAndLimitsRenderFramedJpeg(
      {required List<int> jpegBytes,
      required PhotoFrameSpec spec,
      required FilmRecipe recipe,
      FilmStockId? stockId,
      required int jpegQuality}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(jpegBytes, serializer);
        sse_encode_box_autoadd_photo_frame_spec(spec, serializer);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
        sse_encode_u_8(jpegQuality, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 125)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_list_prim_u_8_strict,
        decodeErrorData: sse_decode_capture_error,
      ),
      constMeta: kCrateApiFramingAndLimitsRenderFramedJpegConstMeta,
      argValues: [jpegBytes, spec, recipe, stockId, jpegQuality],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiFramingAndLimitsRenderFramedJpegConstMeta =>
      const TaskConstMeta(
        debugName: "render_framed_jpeg",
        argNames: ["jpegBytes", "spec", "recipe", "stockId", "jpegQuality"],
      );

  @override
  Uint8List crateApiFramingAndLimitsRenderFramedPhoto(
      {required List<int> photoBytes,
      required PhotoFrameSpec spec,
      required FilmRecipe recipe,
      FilmStockId? stockId,
      required PhotoDeliveryFormat format,
      required int quality}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(photoBytes, serializer);
        sse_encode_box_autoadd_photo_frame_spec(spec, serializer);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
        sse_encode_photo_delivery_format(format, serializer);
        sse_encode_u_8(quality, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 126)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_list_prim_u_8_strict,
        decodeErrorData: sse_decode_capture_error,
      ),
      constMeta: kCrateApiFramingAndLimitsRenderFramedPhotoConstMeta,
      argValues: [photoBytes, spec, recipe, stockId, format, quality],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiFramingAndLimitsRenderFramedPhotoConstMeta =>
      const TaskConstMeta(
        debugName: "render_framed_photo",
        argNames: [
          "photoBytes",
          "spec",
          "recipe",
          "stockId",
          "format",
          "quality"
        ],
      );

  @override
  Uint8List crateApiFramingAndLimitsRenderFramedPreviewBmp(
      {required List<int> previewBytes, required PhotoFrameSpec spec}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(previewBytes, serializer);
        sse_encode_box_autoadd_photo_frame_spec(spec, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 127)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_list_prim_u_8_strict,
        decodeErrorData: sse_decode_capture_error,
      ),
      constMeta: kCrateApiFramingAndLimitsRenderFramedPreviewBmpConstMeta,
      argValues: [previewBytes, spec],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiFramingAndLimitsRenderFramedPreviewBmpConstMeta =>
      const TaskConstMeta(
        debugName: "render_framed_preview_bmp",
        argNames: ["previewBytes", "spec"],
      );

  @override
  LiveViewfinderFrame crateApiViewfinderRenderLiveViewfinderFrame(
      {required LiveViewfinderFrameRequest request}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_live_viewfinder_frame_request(
            request, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 128)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_live_viewfinder_frame,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiViewfinderRenderLiveViewfinderFrameConstMeta,
      argValues: [request],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiViewfinderRenderLiveViewfinderFrameConstMeta =>
      const TaskConstMeta(
        debugName: "render_live_viewfinder_frame",
        argNames: ["request"],
      );
}
