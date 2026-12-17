// GENERATED PART FILE - DO NOT EDIT
// ignore_for_file: unused_import, unused_element, unnecessary_import, duplicate_ignore, invalid_use_of_internal_member, annotate_overrides, non_constant_identifier_names, curly_braces_in_flow_control_structures, prefer_const_literals_to_create_immutables, unused_field

part of 'frb_generated.dart';

abstract class RustLibApiImplWire2 extends RustLibApiImplWire
    implements RustLibApi {
  RustLibApiImplWire2({
    required super.handler,
    required super.wire,
    required super.generalizedFrbRustBinding,
    required super.portManager,
  });

  @override
  double crateApiViewfinderComputeSpotMeterExposureEv(
      {required List<int> rgbBytes,
      required int width,
      required int height,
      required double normX,
      required double normY,
      required double radiusNorm}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(rgbBytes, serializer);
        sse_encode_u_32(width, serializer);
        sse_encode_u_32(height, serializer);
        sse_encode_f_32(normX, serializer);
        sse_encode_f_32(normY, serializer);
        sse_encode_f_32(radiusNorm, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 31)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_f_32,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiViewfinderComputeSpotMeterExposureEvConstMeta,
      argValues: [rgbBytes, width, height, normX, normY, radiusNorm],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiViewfinderComputeSpotMeterExposureEvConstMeta =>
      const TaskConstMeta(
        debugName: "compute_spot_meter_exposure_ev",
        argNames: [
          "rgbBytes",
          "width",
          "height",
          "normX",
          "normY",
          "radiusNorm"
        ],
      );

  @override
  ThinLensDofResult crateApiSsotCameraComputeThinLensDof(
      {required double focalLengthMm,
      required double apertureFNumber,
      required double focusDistanceM,
      required double sensorWidthMm,
      required double sensorHeightMm}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_f_64(focalLengthMm, serializer);
        sse_encode_f_64(apertureFNumber, serializer);
        sse_encode_f_64(focusDistanceM, serializer);
        sse_encode_f_64(sensorWidthMm, serializer);
        sse_encode_f_64(sensorHeightMm, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 32)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_thin_lens_dof_result,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiSsotCameraComputeThinLensDofConstMeta,
      argValues: [
        focalLengthMm,
        apertureFNumber,
        focusDistanceM,
        sensorWidthMm,
        sensorHeightMm
      ],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiSsotCameraComputeThinLensDofConstMeta =>
      const TaskConstMeta(
        debugName: "compute_thin_lens_dof",
        argNames: [
          "focalLengthMm",
          "apertureFNumber",
          "focusDistanceM",
          "sensorWidthMm",
          "sensorHeightMm"
        ],
      );

  @override
  void crateApiGpuCacheConfigureGpuCacheDir({required String dir}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_String(dir, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 33)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_unit,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiGpuCacheConfigureGpuCacheDirConstMeta,
      argValues: [dir],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiGpuCacheConfigureGpuCacheDirConstMeta =>
      const TaskConstMeta(
        debugName: "configure_gpu_cache_dir",
        argNames: ["dir"],
      );

  @override
  FrbRecipeModifier crateApiSsotRecipeEditDocApiCreateDefaultModifierForKind(
      {required ModifierKind kind}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_modifier_kind(kind, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 34)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_frb_recipe_modifier,
        decodeErrorData: null,
      ),
      constMeta:
          kCrateApiSsotRecipeEditDocApiCreateDefaultModifierForKindConstMeta,
      argValues: [kind],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiSsotRecipeEditDocApiCreateDefaultModifierForKindConstMeta =>
          const TaskConstMeta(
            debugName: "create_default_modifier_for_kind",
            argNames: ["kind"],
          );

  @override
  FrbPhotoEditDocument
      crateApiSsotRecipeEditDocApiCycleDocumentModifierBlendMode(
          {required FrbPhotoEditDocument doc,
          required BigInt id,
          required bool isStockLocked}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_frb_photo_edit_document(doc, serializer);
        sse_encode_u_64(id, serializer);
        sse_encode_bool(isStockLocked, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 35)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_frb_photo_edit_document,
        decodeErrorData: sse_decode_String,
      ),
      constMeta:
          kCrateApiSsotRecipeEditDocApiCycleDocumentModifierBlendModeConstMeta,
      argValues: [doc, id, isStockLocked],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiSsotRecipeEditDocApiCycleDocumentModifierBlendModeConstMeta =>
          const TaskConstMeta(
            debugName: "cycle_document_modifier_blend_mode",
            argNames: ["doc", "id", "isStockLocked"],
          );

  @override
  Uint16List crateApiVideoDecodeBmpTo10BitLogFramePacked(
      {required List<int> bmpBytes}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(bmpBytes, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 36)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_list_prim_u_16_strict,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiVideoDecodeBmpTo10BitLogFramePackedConstMeta,
      argValues: [bmpBytes],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiVideoDecodeBmpTo10BitLogFramePackedConstMeta =>
      const TaskConstMeta(
        debugName: "decode_bmp_to_10bit_log_frame_packed",
        argNames: ["bmpBytes"],
      );

  @override
  DecodedRgbBmpFrame crateApiVideoDecodeBmpToRgb8Frame(
      {required List<int> bmpBytes}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(bmpBytes, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 37)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_decoded_rgb_bmp_frame,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiVideoDecodeBmpToRgb8FrameConstMeta,
      argValues: [bmpBytes],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiVideoDecodeBmpToRgb8FrameConstMeta =>
      const TaskConstMeta(
        debugName: "decode_bmp_to_rgb8_frame",
        argNames: ["bmpBytes"],
      );

  @override
  DevelopedFrameManifest crateApiManifestDecodeDevelopedFrameManifest(
      {required String json}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_String(json, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 38)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_developed_frame_manifest,
        decodeErrorData: sse_decode_manifest_codec_error,
      ),
      constMeta: kCrateApiManifestDecodeDevelopedFrameManifestConstMeta,
      argValues: [json],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiManifestDecodeDevelopedFrameManifestConstMeta =>
      const TaskConstMeta(
        debugName: "decode_developed_frame_manifest",
        argNames: ["json"],
      );

  @override
  FilmRecipe crateApiDecodeRecipeDeepLink({required String url}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_String(url, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 39)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_film_recipe,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiDecodeRecipeDeepLinkConstMeta,
      argValues: [url],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiDecodeRecipeDeepLinkConstMeta =>
      const TaskConstMeta(
        debugName: "decode_recipe_deep_link",
        argNames: ["url"],
      );

  @override
  FrbPhotoEditDocument
      crateApiSsotRecipeEditDocApiDecomposeRecipeToEditDocument(
          {required FilmRecipe recipe}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 40)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_frb_photo_edit_document,
        decodeErrorData: null,
      ),
      constMeta:
          kCrateApiSsotRecipeEditDocApiDecomposeRecipeToEditDocumentConstMeta,
      argValues: [recipe],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiSsotRecipeEditDocApiDecomposeRecipeToEditDocumentConstMeta =>
          const TaskConstMeta(
            debugName: "decompose_recipe_to_edit_document",
            argNames: ["recipe"],
          );

  @override
  int crateApiVideoDefault180DegreeShutterForFps({required int fps}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_u_32(fps, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 41)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_u_32,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiVideoDefault180DegreeShutterForFpsConstMeta,
      argValues: [fps],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiVideoDefault180DegreeShutterForFpsConstMeta =>
      const TaskConstMeta(
        debugName: "default_180_degree_shutter_for_fps",
        argNames: ["fps"],
      );

  @override
  GpsTaggingMode crateApiCaptureDefaultGpsTaggingMode() {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 42)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_gps_tagging_mode,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiCaptureDefaultGpsTaggingModeConstMeta,
      argValues: [],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiCaptureDefaultGpsTaggingModeConstMeta =>
      const TaskConstMeta(
        debugName: "default_gps_tagging_mode",
        argNames: [],
      );

  @override
  bool crateApiCaptureMetadataEditDeleteStagedShareFile(
      {required String stagedPath}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_String(stagedPath, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 43)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_bool,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiCaptureMetadataEditDeleteStagedShareFileConstMeta,
      argValues: [stagedPath],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiCaptureMetadataEditDeleteStagedShareFileConstMeta =>
          const TaskConstMeta(
            debugName: "delete_staged_share_file",
            argNames: ["stagedPath"],
          );

  @override
  String crateApiSsotRecipeDescribeRecipeEditDelta(
      {required FilmRecipe previous, required FilmRecipe next}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_film_recipe(previous, serializer);
        sse_encode_box_autoadd_film_recipe(next, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 44)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_String,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiSsotRecipeDescribeRecipeEditDeltaConstMeta,
      argValues: [previous, next],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiSsotRecipeDescribeRecipeEditDeltaConstMeta =>
      const TaskConstMeta(
        debugName: "describe_recipe_edit_delta",
        argNames: ["previous", "next"],
      );

  @override
  FilmRecipe crateApiDeserializeRecipeFromJson({required String jsonStr}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_String(jsonStr, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 45)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_film_recipe,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiDeserializeRecipeFromJsonConstMeta,
      argValues: [jsonStr],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiDeserializeRecipeFromJsonConstMeta =>
      const TaskConstMeta(
        debugName: "deserialize_recipe_from_json",
        argNames: ["jsonStr"],
      );

  @override
  Future<List<SpotHealStroke>> crateApiGradingToolsDetectSensorDustSpots(
      {required List<int> photoBytes,
      required List<SpotHealStroke> existingStrokes,
      required int maxNewSpots}) {
    return handler.executeNormal(NormalTask(
      callFfi: (port_) {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(photoBytes, serializer);
        sse_encode_list_spot_heal_stroke(existingStrokes, serializer);
        sse_encode_u_32(maxNewSpots, serializer);
        pdeCallFfi(generalizedFrbRustBinding, serializer,
            funcId: 46, port: port_);
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_list_spot_heal_stroke,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiGradingToolsDetectSensorDustSpotsConstMeta,
      argValues: [photoBytes, existingStrokes, maxNewSpots],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiGradingToolsDetectSensorDustSpotsConstMeta =>
      const TaskConstMeta(
        debugName: "detect_sensor_dust_spots",
        argNames: ["photoBytes", "existingStrokes", "maxNewSpots"],
      );

  @override
  DevelopedPhotoResult crateApiDevelopBayerRawBytes(
      {required List<int> rawBytes,
      required int width,
      required int height,
      required FilmRecipe recipe,
      FilmStockId? stockId,
      required int jpegQuality,
      required bool includeDng}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(rawBytes, serializer);
        sse_encode_u_32(width, serializer);
        sse_encode_u_32(height, serializer);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
        sse_encode_u_8(jpegQuality, serializer);
        sse_encode_bool(includeDng, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 47)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_developed_photo_result,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiDevelopBayerRawBytesConstMeta,
      argValues: [
        rawBytes,
        width,
        height,
        recipe,
        stockId,
        jpegQuality,
        includeDng
      ],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiDevelopBayerRawBytesConstMeta =>
      const TaskConstMeta(
        debugName: "develop_bayer_raw_bytes",
        argNames: [
          "rawBytes",
          "width",
          "height",
          "recipe",
          "stockId",
          "jpegQuality",
          "includeDng"
        ],
      );

  @override
  DevelopedPhotoResult crateApiDevelopBayerRawBytesWithFormat(
      {required BayerRawDevelopInput input}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_bayer_raw_develop_input(input, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 48)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_developed_photo_result,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiDevelopBayerRawBytesWithFormatConstMeta,
      argValues: [input],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiDevelopBayerRawBytesWithFormatConstMeta =>
      const TaskConstMeta(
        debugName: "develop_bayer_raw_bytes_with_format",
        argNames: ["input"],
      );

  @override
  Future<DevelopedCaptureFile> crateApiCaptureDevelopCaptureFile(
      {required String inputPath,
      required String outputJpegPath,
      required FilmRecipe recipe,
      FilmStockId? stockId,
      required CaptureFinishing finishing,
      required int jpegQuality}) {
    return handler.executeNormal(NormalTask(
      callFfi: (port_) {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_String(inputPath, serializer);
        sse_encode_String(outputJpegPath, serializer);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
        sse_encode_box_autoadd_capture_finishing(finishing, serializer);
        sse_encode_u_8(jpegQuality, serializer);
        pdeCallFfi(generalizedFrbRustBinding, serializer,
            funcId: 49, port: port_);
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_developed_capture_file,
        decodeErrorData: sse_decode_capture_error,
      ),
      constMeta: kCrateApiCaptureDevelopCaptureFileConstMeta,
      argValues: [
        inputPath,
        outputJpegPath,
        recipe,
        stockId,
        finishing,
        jpegQuality
      ],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiCaptureDevelopCaptureFileConstMeta =>
      const TaskConstMeta(
        debugName: "develop_capture_file",
        argNames: [
          "inputPath",
          "outputJpegPath",
          "recipe",
          "stockId",
          "finishing",
          "jpegQuality"
        ],
      );

  @override
  Future<DeliveredCaptureFile> crateApiCaptureDevelopCaptureFileWithDelivery(
      {required String inputPath,
      required String outputPhotoPath,
      required FilmRecipe recipe,
      FilmStockId? stockId,
      required CaptureFinishing finishing,
      required CaptureDeliveryOptions delivery}) {
    return handler.executeNormal(NormalTask(
      callFfi: (port_) {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_String(inputPath, serializer);
        sse_encode_String(outputPhotoPath, serializer);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
        sse_encode_box_autoadd_capture_finishing(finishing, serializer);
        sse_encode_box_autoadd_capture_delivery_options(delivery, serializer);
        pdeCallFfi(generalizedFrbRustBinding, serializer,
            funcId: 50, port: port_);
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_delivered_capture_file,
        decodeErrorData: sse_decode_capture_error,
      ),
      constMeta: kCrateApiCaptureDevelopCaptureFileWithDeliveryConstMeta,
      argValues: [
        inputPath,
        outputPhotoPath,
        recipe,
        stockId,
        finishing,
        delivery
      ],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiCaptureDevelopCaptureFileWithDeliveryConstMeta =>
      const TaskConstMeta(
        debugName: "develop_capture_file_with_delivery",
        argNames: [
          "inputPath",
          "outputPhotoPath",
          "recipe",
          "stockId",
          "finishing",
          "delivery"
        ],
      );

  @override
  DevelopedPhotoResult crateApiDevelopDngBytes(
      {required List<int> dngBytes,
      required FilmRecipe recipe,
      FilmStockId? stockId,
      required int jpegQuality}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(dngBytes, serializer);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
        sse_encode_u_8(jpegQuality, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 51)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_developed_photo_result,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiDevelopDngBytesConstMeta,
      argValues: [dngBytes, recipe, stockId, jpegQuality],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiDevelopDngBytesConstMeta => const TaskConstMeta(
        debugName: "develop_dng_bytes",
        argNames: ["dngBytes", "recipe", "stockId", "jpegQuality"],
      );

  @override
  DevelopedPhotoResult crateApiDevelopDngBytesWithFormat(
      {required List<int> dngBytes,
      required FilmRecipe recipe,
      FilmStockId? stockId,
      required PhotoDeliveryFormat format,
      required int quality}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(dngBytes, serializer);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
        sse_encode_photo_delivery_format(format, serializer);
        sse_encode_u_8(quality, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 52)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_developed_photo_result,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiDevelopDngBytesWithFormatConstMeta,
      argValues: [dngBytes, recipe, stockId, format, quality],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiDevelopDngBytesWithFormatConstMeta =>
      const TaskConstMeta(
        debugName: "develop_dng_bytes_with_format",
        argNames: ["dngBytes", "recipe", "stockId", "format", "quality"],
      );

  @override
  DevelopedPhotoResult crateApiDevelopEncodedImageBytes(
      {required List<int> encodedBytes,
      required FilmRecipe recipe,
      FilmStockId? stockId,
      required int jpegQuality}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(encodedBytes, serializer);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
        sse_encode_u_8(jpegQuality, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 53)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_developed_photo_result,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiDevelopEncodedImageBytesConstMeta,
      argValues: [encodedBytes, recipe, stockId, jpegQuality],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiDevelopEncodedImageBytesConstMeta =>
      const TaskConstMeta(
        debugName: "develop_encoded_image_bytes",
        argNames: ["encodedBytes", "recipe", "stockId", "jpegQuality"],
      );

  @override
  DevelopedPhotoResult crateApiDevelopEncodedImageBytesWithFormat(
      {required List<int> encodedBytes,
      required FilmRecipe recipe,
      FilmStockId? stockId,
      required PhotoDeliveryFormat format,
      required int quality}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(encodedBytes, serializer);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
        sse_encode_photo_delivery_format(format, serializer);
        sse_encode_u_8(quality, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 54)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_developed_photo_result,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiDevelopEncodedImageBytesWithFormatConstMeta,
      argValues: [encodedBytes, recipe, stockId, format, quality],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiDevelopEncodedImageBytesWithFormatConstMeta =>
      const TaskConstMeta(
        debugName: "develop_encoded_image_bytes_with_format",
        argNames: ["encodedBytes", "recipe", "stockId", "format", "quality"],
      );

  @override
  List<Uint8List> crateApiVideoDevelopLogVideoClipFrames(
      {required List<Uint16List> logFrames10Bit,
      required int width,
      required int height,
      required FilmRecipe recipe,
      required HardwareLogSource source,
      FilmStockId? stockId}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_list_prim_u_16_strict(logFrames10Bit, serializer);
        sse_encode_u_32(width, serializer);
        sse_encode_u_32(height, serializer);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_hardware_log_source(source, serializer);
        sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 55)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_list_list_prim_u_8_strict,
        decodeErrorData: sse_decode_capture_error,
      ),
      constMeta: kCrateApiVideoDevelopLogVideoClipFramesConstMeta,
      argValues: [logFrames10Bit, width, height, recipe, source, stockId],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiVideoDevelopLogVideoClipFramesConstMeta =>
      const TaskConstMeta(
        debugName: "develop_log_video_clip_frames",
        argNames: [
          "logFrames10Bit",
          "width",
          "height",
          "recipe",
          "source",
          "stockId"
        ],
      );

  @override
  Uint8List crateApiVideoDevelopLogVideoFrame(
      {required List<int> logFrame10Bit,
      required int width,
      required int height,
      required FilmRecipe recipe,
      required HardwareLogSource source}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_16_loose(logFrame10Bit, serializer);
        sse_encode_u_32(width, serializer);
        sse_encode_u_32(height, serializer);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_hardware_log_source(source, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 56)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_list_prim_u_8_strict,
        decodeErrorData: sse_decode_capture_error,
      ),
      constMeta: kCrateApiVideoDevelopLogVideoFrameConstMeta,
      argValues: [logFrame10Bit, width, height, recipe, source],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiVideoDevelopLogVideoFrameConstMeta =>
      const TaskConstMeta(
        debugName: "develop_log_video_frame",
        argNames: ["logFrame10Bit", "width", "height", "recipe", "source"],
      );

  @override
  DevelopedPhotoResult crateApiDevelopRgbImage(
      {required List<int> rgbBytes,
      required int width,
      required int height,
      required FilmRecipe recipe,
      FilmStockId? stockId,
      required int jpegQuality}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(rgbBytes, serializer);
        sse_encode_u_32(width, serializer);
        sse_encode_u_32(height, serializer);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
        sse_encode_u_8(jpegQuality, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 57)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_developed_photo_result,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiDevelopRgbImageConstMeta,
      argValues: [rgbBytes, width, height, recipe, stockId, jpegQuality],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiDevelopRgbImageConstMeta => const TaskConstMeta(
        debugName: "develop_rgb_image",
        argNames: [
          "rgbBytes",
          "width",
          "height",
          "recipe",
          "stockId",
          "jpegQuality"
        ],
      );

  @override
  TiffOrientation crateApiCaptureDngTiffOrientation(
      {required int sensorOrientationDegrees,
      required LensFacing lensFacing,
      required CaptureOrientation captureOrientation}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_u_32(sensorOrientationDegrees, serializer);
        sse_encode_lens_facing(lensFacing, serializer);
        sse_encode_capture_orientation(captureOrientation, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 58)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_tiff_orientation,
        decodeErrorData: sse_decode_capture_error,
      ),
      constMeta: kCrateApiCaptureDngTiffOrientationConstMeta,
      argValues: [sensorOrientationDegrees, lensFacing, captureOrientation],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiCaptureDngTiffOrientationConstMeta =>
      const TaskConstMeta(
        debugName: "dng_tiff_orientation",
        argNames: [
          "sensorOrientationDegrees",
          "lensFacing",
          "captureOrientation"
        ],
      );

  @override
  String crateApiManifestEncodeDevelopedFrameManifest(
      {required DevelopedFrameManifest manifest}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_developed_frame_manifest(manifest, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 59)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_String,
        decodeErrorData: sse_decode_manifest_codec_error,
      ),
      constMeta: kCrateApiManifestEncodeDevelopedFrameManifestConstMeta,
      argValues: [manifest],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiManifestEncodeDevelopedFrameManifestConstMeta =>
      const TaskConstMeta(
        debugName: "encode_developed_frame_manifest",
        argNames: ["manifest"],
      );

  @override
  QrMatrix crateApiQrAndCardsEncodeQrMatrix({required String payload}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_String(payload, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 60)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_qr_matrix,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiQrAndCardsEncodeQrMatrixConstMeta,
      argValues: [payload],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiQrAndCardsEncodeQrMatrixConstMeta =>
      const TaskConstMeta(
        debugName: "encode_qr_matrix",
        argNames: ["payload"],
      );

  @override
  String crateApiEncodeRecipeDeepLink({required FilmRecipe recipe}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 61)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_String,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiEncodeRecipeDeepLinkConstMeta,
      argValues: [recipe],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiEncodeRecipeDeepLinkConstMeta =>
      const TaskConstMeta(
        debugName: "encode_recipe_deep_link",
        argNames: ["recipe"],
      );
}
