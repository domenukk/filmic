// GENERATED PART FILE - DO NOT EDIT
// ignore_for_file: unused_import, unused_element, unnecessary_import, duplicate_ignore, invalid_use_of_internal_member, annotate_overrides, non_constant_identifier_names, curly_braces_in_flow_control_structures, prefer_const_literals_to_create_immutables, unused_field

part of 'frb_generated.dart';

abstract class RustLibApiImplWire6 extends RustLibApiImplWire5
    implements RustLibApi {
  RustLibApiImplWire6({
    required super.handler,
    required super.wire,
    required super.generalizedFrbRustBinding,
    required super.portManager,
  });

  @override
  FilmRecipe crateApiSanitizeRecipe({required FilmRecipe recipe}) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_box_autoadd_film_recipe(recipe, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 142,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_film_recipe,
          decodeErrorData: null,
        ),
        constMeta: kCrateApiSanitizeRecipeConstMeta,
        argValues: [recipe],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiSanitizeRecipeConstMeta =>
      const TaskConstMeta(debugName: "sanitize_recipe", argNames: ["recipe"]);

  @override
  String crateApiSsotRecipeEditDocApiSavedFilterStackToJson({
    required FrbSavedFilterStackDocument stack,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_box_autoadd_frb_saved_filter_stack_document(
            stack,
            serializer,
          );
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 143,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_String,
          decodeErrorData: sse_decode_String,
        ),
        constMeta: kCrateApiSsotRecipeEditDocApiSavedFilterStackToJsonConstMeta,
        argValues: [stack],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiSsotRecipeEditDocApiSavedFilterStackToJsonConstMeta =>
      const TaskConstMeta(
        debugName: "saved_filter_stack_to_json",
        argNames: ["stack"],
      );

  @override
  QrScanDetection? crateApiQrAndCardsScanQrFromEncodedImage({
    required List<int> imageBytes,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_list_prim_u_8_loose(imageBytes, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 144,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_opt_box_autoadd_qr_scan_detection,
          decodeErrorData: sse_decode_capture_error,
        ),
        constMeta: kCrateApiQrAndCardsScanQrFromEncodedImageConstMeta,
        argValues: [imageBytes],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiQrAndCardsScanQrFromEncodedImageConstMeta =>
      const TaskConstMeta(
        debugName: "scan_qr_from_encoded_image",
        argNames: ["imageBytes"],
      );

  @override
  QrScanDetection? crateApiQrAndCardsScanQrFromRgb8({
    required List<int> rgbBytes,
    required int width,
    required int height,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_list_prim_u_8_loose(rgbBytes, serializer);
          sse_encode_u_32(width, serializer);
          sse_encode_u_32(height, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 145,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_opt_box_autoadd_qr_scan_detection,
          decodeErrorData: null,
        ),
        constMeta: kCrateApiQrAndCardsScanQrFromRgb8ConstMeta,
        argValues: [rgbBytes, width, height],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiQrAndCardsScanQrFromRgb8ConstMeta =>
      const TaskConstMeta(
        debugName: "scan_qr_from_rgb8",
        argNames: ["rgbBytes", "width", "height"],
      );

  @override
  Uint8List crateApiCaptureMetadataEditScrubDngMetadataForShare({
    required List<int> dngBytes,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_list_prim_u_8_loose(dngBytes, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 146,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_list_prim_u_8_strict,
          decodeErrorData: sse_decode_String,
        ),
        constMeta:
            kCrateApiCaptureMetadataEditScrubDngMetadataForShareConstMeta,
        argValues: [dngBytes],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiCaptureMetadataEditScrubDngMetadataForShareConstMeta =>
      const TaskConstMeta(
        debugName: "scrub_dng_metadata_for_share",
        argNames: ["dngBytes"],
      );

  @override
  void crateApiCaptureMetadataEditScrubVideoLocationFileForShare({
    required String inputPath,
    required String outputPath,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_String(inputPath, serializer);
          sse_encode_String(outputPath, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 147,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_unit,
          decodeErrorData: sse_decode_String,
        ),
        constMeta:
            kCrateApiCaptureMetadataEditScrubVideoLocationFileForShareConstMeta,
        argValues: [inputPath, outputPath],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiCaptureMetadataEditScrubVideoLocationFileForShareConstMeta =>
      const TaskConstMeta(
        debugName: "scrub_video_location_file_for_share",
        argNames: ["inputPath", "outputPath"],
      );

  @override
  Uint8List crateApiCaptureMetadataEditScrubVideoLocationForShare({
    required List<int> videoBytes,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_list_prim_u_8_loose(videoBytes, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 148,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_list_prim_u_8_strict,
          decodeErrorData: sse_decode_String,
        ),
        constMeta:
            kCrateApiCaptureMetadataEditScrubVideoLocationForShareConstMeta,
        argValues: [videoBytes],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiCaptureMetadataEditScrubVideoLocationForShareConstMeta =>
      const TaskConstMeta(
        debugName: "scrub_video_location_for_share",
        argNames: ["videoBytes"],
      );

  @override
  Uint8List crateApiCaptureMetadataEditScrubVideoMetadataForShare({
    required List<int> videoBytes,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_list_prim_u_8_loose(videoBytes, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 149,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_list_prim_u_8_strict,
          decodeErrorData: sse_decode_String,
        ),
        constMeta:
            kCrateApiCaptureMetadataEditScrubVideoMetadataForShareConstMeta,
        argValues: [videoBytes],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiCaptureMetadataEditScrubVideoMetadataForShareConstMeta =>
      const TaskConstMeta(
        debugName: "scrub_video_metadata_for_share",
        argNames: ["videoBytes"],
      );

  @override
  FrbWindowsCameraFormat crateApiSelectBestWindowsCameraFormat({
    required List<FrbWindowsCameraFormat> options,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_list_frb_windows_camera_format(options, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 150,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_frb_windows_camera_format,
          decodeErrorData: null,
        ),
        constMeta: kCrateApiSelectBestWindowsCameraFormatConstMeta,
        argValues: [options],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiSelectBestWindowsCameraFormatConstMeta =>
      const TaskConstMeta(
        debugName: "select_best_windows_camera_format",
        argNames: ["options"],
      );

  @override
  String crateApiSerializeRecipeToJson({required FilmRecipe recipe}) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_box_autoadd_film_recipe(recipe, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 151,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_String,
          decodeErrorData: sse_decode_String,
        ),
        constMeta: kCrateApiSerializeRecipeToJsonConstMeta,
        argValues: [recipe],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiSerializeRecipeToJsonConstMeta =>
      const TaskConstMeta(
        debugName: "serialize_recipe_to_json",
        argNames: ["recipe"],
      );

  @override
  double crateApiFramingAndLimitsSetActiveEditCropFactor({
    required double cropFactor,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_f_32(cropFactor, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 152,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_f_32,
          decodeErrorData: null,
        ),
        constMeta: kCrateApiFramingAndLimitsSetActiveEditCropFactorConstMeta,
        argValues: [cropFactor],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiFramingAndLimitsSetActiveEditCropFactorConstMeta =>
      const TaskConstMeta(
        debugName: "set_active_edit_crop_factor",
        argNames: ["cropFactor"],
      );

  @override
  FilmRecipe crateApiSetActiveEngineRecipe({required FilmRecipe recipe}) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_box_autoadd_film_recipe(recipe, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 153,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_film_recipe,
          decodeErrorData: null,
        ),
        constMeta: kCrateApiSetActiveEngineRecipeConstMeta,
        argValues: [recipe],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiSetActiveEngineRecipeConstMeta =>
      const TaskConstMeta(
        debugName: "set_active_engine_recipe",
        argNames: ["recipe"],
      );

  @override
  FrbPhotoEditDocument crateApiSsotRecipeEditDocApiSetDocumentModifierStrength({
    required FrbPhotoEditDocument doc,
    required BigInt id,
    required double strength,
    required bool isStockLocked,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_box_autoadd_frb_photo_edit_document(doc, serializer);
          sse_encode_u_64(id, serializer);
          sse_encode_f_32(strength, serializer);
          sse_encode_bool(isStockLocked, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 154,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_frb_photo_edit_document,
          decodeErrorData: sse_decode_String,
        ),
        constMeta:
            kCrateApiSsotRecipeEditDocApiSetDocumentModifierStrengthConstMeta,
        argValues: [doc, id, strength, isStockLocked],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiSsotRecipeEditDocApiSetDocumentModifierStrengthConstMeta =>
      const TaskConstMeta(
        debugName: "set_document_modifier_strength",
        argNames: ["doc", "id", "strength", "isStockLocked"],
      );

  @override
  BoundedExposureResult crateApiFramingAndLimitsSolveBoundedAutoExposure({
    required MeteredExposureInput metered,
    required SensorExposureCapabilities sensor,
    required AutoExposureLimits limits,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_box_autoadd_metered_exposure_input(metered, serializer);
          sse_encode_box_autoadd_sensor_exposure_capabilities(
            sensor,
            serializer,
          );
          sse_encode_box_autoadd_auto_exposure_limits(limits, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 155,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_bounded_exposure_result,
          decodeErrorData: null,
        ),
        constMeta: kCrateApiFramingAndLimitsSolveBoundedAutoExposureConstMeta,
        argValues: [metered, sensor, limits],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiFramingAndLimitsSolveBoundedAutoExposureConstMeta =>
      const TaskConstMeta(
        debugName: "solve_bounded_auto_exposure",
        argNames: ["metered", "sensor", "limits"],
      );

  @override
  double crateApiGradingToolsSolveTwoPointHorizonRoll({
    required double startX,
    required double startY,
    required double endX,
    required double endY,
    required double aspectRatio,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_f_32(startX, serializer);
          sse_encode_f_32(startY, serializer);
          sse_encode_f_32(endX, serializer);
          sse_encode_f_32(endY, serializer);
          sse_encode_f_32(aspectRatio, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 156,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_f_32,
          decodeErrorData: null,
        ),
        constMeta: kCrateApiGradingToolsSolveTwoPointHorizonRollConstMeta,
        argValues: [startX, startY, endX, endY, aspectRatio],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiGradingToolsSolveTwoPointHorizonRollConstMeta =>
      const TaskConstMeta(
        debugName: "solve_two_point_horizon_roll",
        argNames: ["startX", "startY", "endX", "endY", "aspectRatio"],
      );

  @override
  WebAutoExposureDecision crateApiSsotCameraSolveWebBoundedAutoExposureStep({
    required WebAutoExposureInput input,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_box_autoadd_web_auto_exposure_input(input, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 157,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_web_auto_exposure_decision,
          decodeErrorData: null,
        ),
        constMeta: kCrateApiSsotCameraSolveWebBoundedAutoExposureStepConstMeta,
        argValues: [input],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiSsotCameraSolveWebBoundedAutoExposureStepConstMeta =>
      const TaskConstMeta(
        debugName: "solve_web_bounded_auto_exposure_step",
        argNames: ["input"],
      );

  @override
  StabilizedExposureReadout
  crateApiFramingAndLimitsStabilizeAutoExposureReadout({
    required AutoExposureReadoutInput input,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_box_autoadd_auto_exposure_readout_input(input, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 158,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_stabilized_exposure_readout,
          decodeErrorData: null,
        ),
        constMeta:
            kCrateApiFramingAndLimitsStabilizeAutoExposureReadoutConstMeta,
        argValues: [input],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiFramingAndLimitsStabilizeAutoExposureReadoutConstMeta =>
      const TaskConstMeta(
        debugName: "stabilize_auto_exposure_readout",
        argNames: ["input"],
      );

  @override
  Future<String> crateApiCaptureMetadataEditStageScrubbedVideoFileForShare({
    required String sourcePath,
    required String displayFileName,
  }) {
    return handler.executeNormal(
      NormalTask(
        callFfi: (port_) {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_String(sourcePath, serializer);
          sse_encode_String(displayFileName, serializer);
          pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 159,
            port: port_,
          );
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_String,
          decodeErrorData: sse_decode_String,
        ),
        constMeta:
            kCrateApiCaptureMetadataEditStageScrubbedVideoFileForShareConstMeta,
        argValues: [sourcePath, displayFileName],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiCaptureMetadataEditStageScrubbedVideoFileForShareConstMeta =>
      const TaskConstMeta(
        debugName: "stage_scrubbed_video_file_for_share",
        argNames: ["sourcePath", "displayFileName"],
      );

  @override
  ImuOrientationState crateApiSsotCameraStepImuOrientationFilter({
    required ImuOrientationState prev,
    required ImuSampleInput sample,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_box_autoadd_imu_orientation_state(prev, serializer);
          sse_encode_box_autoadd_imu_sample_input(sample, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 160,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_imu_orientation_state,
          decodeErrorData: null,
        ),
        constMeta: kCrateApiSsotCameraStepImuOrientationFilterConstMeta,
        argValues: [prev, sample],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiSsotCameraStepImuOrientationFilterConstMeta =>
      const TaskConstMeta(
        debugName: "step_imu_orientation_filter",
        argNames: ["prev", "sample"],
      );

  @override
  Uint8List crateApiCaptureMetadataEditStripMetadataForShare({
    required List<int> encodedBytes,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_list_prim_u_8_loose(encodedBytes, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 161,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_list_prim_u_8_strict,
          decodeErrorData: sse_decode_String,
        ),
        constMeta: kCrateApiCaptureMetadataEditStripMetadataForShareConstMeta,
        argValues: [encodedBytes],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiCaptureMetadataEditStripMetadataForShareConstMeta =>
      const TaskConstMeta(
        debugName: "strip_metadata_for_share",
        argNames: ["encodedBytes"],
      );

  @override
  Uint8List crateApiCaptureMetadataEditStripPhotoLocationForShare({
    required List<int> photoBytes,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_list_prim_u_8_loose(photoBytes, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 162,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_list_prim_u_8_strict,
          decodeErrorData: sse_decode_String,
        ),
        constMeta:
            kCrateApiCaptureMetadataEditStripPhotoLocationForShareConstMeta,
        argValues: [photoBytes],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiCaptureMetadataEditStripPhotoLocationForShareConstMeta =>
      const TaskConstMeta(
        debugName: "strip_photo_location_for_share",
        argNames: ["photoBytes"],
      );

  @override
  SpotHealOffsetSuggestion crateApiGradingToolsSuggestSpotHealSource({
    required List<int> photoBytes,
    required double startX,
    required double startY,
    required double endX,
    required double endY,
    required double radius,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_list_prim_u_8_loose(photoBytes, serializer);
          sse_encode_f_32(startX, serializer);
          sse_encode_f_32(startY, serializer);
          sse_encode_f_32(endX, serializer);
          sse_encode_f_32(endY, serializer);
          sse_encode_f_32(radius, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 163,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_spot_heal_offset_suggestion,
          decodeErrorData: sse_decode_String,
        ),
        constMeta: kCrateApiGradingToolsSuggestSpotHealSourceConstMeta,
        argValues: [photoBytes, startX, startY, endX, endY, radius],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiGradingToolsSuggestSpotHealSourceConstMeta =>
      const TaskConstMeta(
        debugName: "suggest_spot_heal_source",
        argNames: ["photoBytes", "startX", "startY", "endX", "endY", "radius"],
      );

  @override
  BigInt crateApiCaptureMetadataEditSweepExpiredStagedShareFiles({
    required BigInt maxAgeSeconds,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_u_64(maxAgeSeconds, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 164,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_u_64,
          decodeErrorData: sse_decode_String,
        ),
        constMeta:
            kCrateApiCaptureMetadataEditSweepExpiredStagedShareFilesConstMeta,
        argValues: [maxAgeSeconds],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiCaptureMetadataEditSweepExpiredStagedShareFilesConstMeta =>
      const TaskConstMeta(
        debugName: "sweep_expired_staged_share_files",
        argNames: ["maxAgeSeconds"],
      );

  @override
  FrbPhotoEditDocument
  crateApiSsotRecipeEditDocApiSwitchDocumentStockPreservingLayers({
    required FrbPhotoEditDocument doc,
    required FilmRecipe newStockRecipe,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_box_autoadd_frb_photo_edit_document(doc, serializer);
          sse_encode_box_autoadd_film_recipe(newStockRecipe, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 165,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_frb_photo_edit_document,
          decodeErrorData: null,
        ),
        constMeta:
            kCrateApiSsotRecipeEditDocApiSwitchDocumentStockPreservingLayersConstMeta,
        argValues: [doc, newStockRecipe],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiSsotRecipeEditDocApiSwitchDocumentStockPreservingLayersConstMeta =>
      const TaskConstMeta(
        debugName: "switch_document_stock_preserving_layers",
        argNames: ["doc", "newStockRecipe"],
      );

  @override
  FrbPhotoEditDocument crateApiSsotRecipeEditDocApiToggleDocumentModifier({
    required FrbPhotoEditDocument doc,
    required BigInt id,
    required bool isStockLocked,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_box_autoadd_frb_photo_edit_document(doc, serializer);
          sse_encode_u_64(id, serializer);
          sse_encode_bool(isStockLocked, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 166,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_frb_photo_edit_document,
          decodeErrorData: sse_decode_String,
        ),
        constMeta: kCrateApiSsotRecipeEditDocApiToggleDocumentModifierConstMeta,
        argValues: [doc, id, isStockLocked],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiSsotRecipeEditDocApiToggleDocumentModifierConstMeta =>
      const TaskConstMeta(
        debugName: "toggle_document_modifier",
        argNames: ["doc", "id", "isStockLocked"],
      );

  @override
  AfTrackingUpdate crateApiViewfinderUpdateAfSubjectTracker({
    required List<int> rgbBytes,
    required int width,
    required int height,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_list_prim_u_8_loose(rgbBytes, serializer);
          sse_encode_u_32(width, serializer);
          sse_encode_u_32(height, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 167,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_af_tracking_update,
          decodeErrorData: null,
        ),
        constMeta: kCrateApiViewfinderUpdateAfSubjectTrackerConstMeta,
        argValues: [rgbBytes, width, height],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiViewfinderUpdateAfSubjectTrackerConstMeta =>
      const TaskConstMeta(
        debugName: "update_af_subject_tracker",
        argNames: ["rgbBytes", "width", "height"],
      );

  @override
  FrbPhotoEditDocument crateApiSsotRecipeEditDocApiUpsertDocumentModifier({
    required FrbPhotoEditDocument doc,
    required FrbRecipeModifier modifier,
    required bool isStockLocked,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_box_autoadd_frb_photo_edit_document(doc, serializer);
          sse_encode_box_autoadd_frb_recipe_modifier(modifier, serializer);
          sse_encode_bool(isStockLocked, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 168,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_frb_photo_edit_document,
          decodeErrorData: sse_decode_String,
        ),
        constMeta: kCrateApiSsotRecipeEditDocApiUpsertDocumentModifierConstMeta,
        argValues: [doc, modifier, isStockLocked],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiSsotRecipeEditDocApiUpsertDocumentModifierConstMeta =>
      const TaskConstMeta(
        debugName: "upsert_document_modifier",
        argNames: ["doc", "modifier", "isStockLocked"],
      );
}
