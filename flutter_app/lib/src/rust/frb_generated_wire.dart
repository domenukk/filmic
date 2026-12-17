// GENERATED PART FILE - DO NOT EDIT
// ignore_for_file: unused_import, unused_element, unnecessary_import, duplicate_ignore, invalid_use_of_internal_member, annotate_overrides, non_constant_identifier_names, curly_braces_in_flow_control_structures, prefer_const_literals_to_create_immutables, unused_field

part of 'frb_generated.dart';

abstract class RustLibApiImplWire extends RustLibApiImplSseEncode4
    implements RustLibApi {
  RustLibApiImplWire({
    required super.handler,
    required super.wire,
    required super.generalizedFrbRustBinding,
    required super.portManager,
  });

  @override
  List<FrbVideoGradeKeyframe>
      crateApiSsotRecipeEditDocApiApplyClipLayerChangeToVideoKeyframes(
          {required List<FrbVideoGradeKeyframe> keyframes,
          FilmRecipe? newStockRecipe,
          required List<FrbRecipeModifier> modifiersToApply,
          required List<ModifierKind> removedModifierKinds}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_frb_video_grade_keyframe(keyframes, serializer);
        sse_encode_opt_box_autoadd_film_recipe(newStockRecipe, serializer);
        sse_encode_list_frb_recipe_modifier(modifiersToApply, serializer);
        sse_encode_list_modifier_kind(removedModifierKinds, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 1)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_list_frb_video_grade_keyframe,
        decodeErrorData: null,
      ),
      constMeta:
          kCrateApiSsotRecipeEditDocApiApplyClipLayerChangeToVideoKeyframesConstMeta,
      argValues: [
        keyframes,
        newStockRecipe,
        modifiersToApply,
        removedModifierKinds
      ],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiSsotRecipeEditDocApiApplyClipLayerChangeToVideoKeyframesConstMeta =>
          const TaskConstMeta(
            debugName: "apply_clip_layer_change_to_video_keyframes",
            argNames: [
              "keyframes",
              "newStockRecipe",
              "modifiersToApply",
              "removedModifierKinds"
            ],
          );

  @override
  FilmRecipe crateApiSsotRecipeApplyFilmPushPullStops(
      {required FilmRecipe recipe, required double deltaStops}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_f_32(deltaStops, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 2)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_film_recipe,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiSsotRecipeApplyFilmPushPullStopsConstMeta,
      argValues: [recipe, deltaStops],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiSsotRecipeApplyFilmPushPullStopsConstMeta =>
      const TaskConstMeta(
        debugName: "apply_film_push_pull_stops",
        argNames: ["recipe", "deltaStops"],
      );

  @override
  FilmRecipe crateApiSsotRecipeApplyFilmSimPreservingRawDevelop(
      {required FilmRecipe filmSim, required FilmRecipe rawState}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_film_recipe(filmSim, serializer);
        sse_encode_box_autoadd_film_recipe(rawState, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 3)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_film_recipe,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiSsotRecipeApplyFilmSimPreservingRawDevelopConstMeta,
      argValues: [filmSim, rawState],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiSsotRecipeApplyFilmSimPreservingRawDevelopConstMeta =>
          const TaskConstMeta(
            debugName: "apply_film_sim_preserving_raw_develop",
            argNames: ["filmSim", "rawState"],
          );

  @override
  FrbPhotoEditDocument crateApiSsotRecipeEditDocApiApplyFilterStackToDocument(
      {required FrbPhotoEditDocument doc,
      required FrbSavedFilterStackDocument stack,
      required bool append,
      required bool isStockLocked}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_frb_photo_edit_document(doc, serializer);
        sse_encode_box_autoadd_frb_saved_filter_stack_document(
            stack, serializer);
        sse_encode_bool(append, serializer);
        sse_encode_bool(isStockLocked, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 4)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_frb_photo_edit_document,
        decodeErrorData: sse_decode_String,
      ),
      constMeta:
          kCrateApiSsotRecipeEditDocApiApplyFilterStackToDocumentConstMeta,
      argValues: [doc, stack, append, isStockLocked],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiSsotRecipeEditDocApiApplyFilterStackToDocumentConstMeta =>
          const TaskConstMeta(
            debugName: "apply_filter_stack_to_document",
            argNames: ["doc", "stack", "append", "isStockLocked"],
          );

  @override
  FilmRecipe crateApiSsotRecipeApplyInteractiveLodMode(
      {required FilmRecipe recipe, required FrbInteractiveLodMode mode}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_box_autoadd_frb_interactive_lod_mode(mode, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 5)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_film_recipe,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiSsotRecipeApplyInteractiveLodModeConstMeta,
      argValues: [recipe, mode],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiSsotRecipeApplyInteractiveLodModeConstMeta =>
      const TaskConstMeta(
        debugName: "apply_interactive_lod_mode",
        argNames: ["recipe", "mode"],
      );

  @override
  FilmRecipe crateApiSsotRecipeApplyMonoContrastFilterPreservingMatrix(
      {required FilmRecipe recipe,
      required MonoContrastFilter filter,
      required List<double> baselineColorMatrix}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_film_recipe(recipe, serializer);
        sse_encode_mono_contrast_filter(filter, serializer);
        sse_encode_list_prim_f_32_loose(baselineColorMatrix, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 6)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_film_recipe,
        decodeErrorData: null,
      ),
      constMeta:
          kCrateApiSsotRecipeApplyMonoContrastFilterPreservingMatrixConstMeta,
      argValues: [recipe, filter, baselineColorMatrix],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiSsotRecipeApplyMonoContrastFilterPreservingMatrixConstMeta =>
          const TaskConstMeta(
            debugName: "apply_mono_contrast_filter_preserving_matrix",
            argNames: ["recipe", "filter", "baselineColorMatrix"],
          );

  @override
  FilmRecipe crateApiCaptureApplyRollCharacter(
      {required FilmRecipe base,
      required RollCharacter character,
      required int frameIndexOneBased}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_film_recipe(base, serializer);
        sse_encode_box_autoadd_roll_character(character, serializer);
        sse_encode_u_32(frameIndexOneBased, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 7)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_film_recipe,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiCaptureApplyRollCharacterConstMeta,
      argValues: [base, character, frameIndexOneBased],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiCaptureApplyRollCharacterConstMeta =>
      const TaskConstMeta(
        debugName: "apply_roll_character",
        argNames: ["base", "character", "frameIndexOneBased"],
      );

  @override
  FilmRecipe crateApiFramingAndLimitsApplySoftwareManualExposure(
      {required FilmRecipe target,
      required bool hwHandlesShutter,
      required bool hwHandlesIso,
      required int nativeStockIso,
      required double shutterSpeedS}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_film_recipe(target, serializer);
        sse_encode_bool(hwHandlesShutter, serializer);
        sse_encode_bool(hwHandlesIso, serializer);
        sse_encode_u_32(nativeStockIso, serializer);
        sse_encode_f_64(shutterSpeedS, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 8)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_film_recipe,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiFramingAndLimitsApplySoftwareManualExposureConstMeta,
      argValues: [
        target,
        hwHandlesShutter,
        hwHandlesIso,
        nativeStockIso,
        shutterSpeedS
      ],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiFramingAndLimitsApplySoftwareManualExposureConstMeta =>
          const TaskConstMeta(
            debugName: "apply_software_manual_exposure",
            argNames: [
              "target",
              "hwHandlesShutter",
              "hwHandlesIso",
              "nativeStockIso",
              "shutterSpeedS"
            ],
          );

  @override
  String crateApiBlendCubeLutTextStrength(
      {required String cubeText, required double strength}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_String(cubeText, serializer);
        sse_encode_f_64(strength, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 9)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_String,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiBlendCubeLutTextStrengthConstMeta,
      argValues: [cubeText, strength],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiBlendCubeLutTextStrengthConstMeta =>
      const TaskConstMeta(
        debugName: "blend_cube_lut_text_strength",
        argNames: ["cubeText", "strength"],
      );

  @override
  Uint8List crateApiVideoBuild10BitMp4ColrBox(
      {required HardwareLogSource source, required int bitDepth}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_hardware_log_source(source, serializer);
        sse_encode_u_8(bitDepth, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 10)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_list_prim_u_8_strict,
        decodeErrorData: sse_decode_capture_error,
      ),
      constMeta: kCrateApiVideoBuild10BitMp4ColrBoxConstMeta,
      argValues: [source, bitDepth],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiVideoBuild10BitMp4ColrBoxConstMeta =>
      const TaskConstMeta(
        debugName: "build_10bit_mp4_colr_box",
        argNames: ["source", "bitDepth"],
      );

  @override
  DevelopedFrameManifest crateApiManifestBuildDevelopedFrameManifest(
      {required int width,
      required int height,
      required String executionBackend,
      required double processingTimeMs,
      required FrameScopes scopes,
      RawMetadataInfo? rawMetadata,
      GpsCoordinates? gps}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_u_32(width, serializer);
        sse_encode_u_32(height, serializer);
        sse_encode_String(executionBackend, serializer);
        sse_encode_f_32(processingTimeMs, serializer);
        sse_encode_box_autoadd_frame_scopes(scopes, serializer);
        sse_encode_opt_box_autoadd_raw_metadata_info(rawMetadata, serializer);
        sse_encode_opt_box_autoadd_gps_coordinates(gps, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 11)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_developed_frame_manifest,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiManifestBuildDevelopedFrameManifestConstMeta,
      argValues: [
        width,
        height,
        executionBackend,
        processingTimeMs,
        scopes,
        rawMetadata,
        gps
      ],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiManifestBuildDevelopedFrameManifestConstMeta =>
      const TaskConstMeta(
        debugName: "build_developed_frame_manifest",
        argNames: [
          "width",
          "height",
          "executionBackend",
          "processingTimeMs",
          "scopes",
          "rawMetadata",
          "gps"
        ],
      );

  @override
  Uint8List crateApiVideoBuildMinimalMp4Container(
      {required int width,
      required int height,
      required int fps,
      required int durationMs,
      required int orientationDegrees,
      Uint8List? colrBoxBytes,
      required String payloadTag}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_u_32(width, serializer);
        sse_encode_u_32(height, serializer);
        sse_encode_u_32(fps, serializer);
        sse_encode_u_32(durationMs, serializer);
        sse_encode_i_32(orientationDegrees, serializer);
        sse_encode_opt_list_prim_u_8_strict(colrBoxBytes, serializer);
        sse_encode_String(payloadTag, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 12)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_list_prim_u_8_strict,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiVideoBuildMinimalMp4ContainerConstMeta,
      argValues: [
        width,
        height,
        fps,
        durationMs,
        orientationDegrees,
        colrBoxBytes,
        payloadTag
      ],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiVideoBuildMinimalMp4ContainerConstMeta =>
      const TaskConstMeta(
        debugName: "build_minimal_mp4_container",
        argNames: [
          "width",
          "height",
          "fps",
          "durationMs",
          "orientationDegrees",
          "colrBoxBytes",
          "payloadTag"
        ],
      );

  @override
  Uint16List crateApiVideoBuildSynthetic10BitLogFrameSamples(
      {required int width, required int height, required int frameIndex}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_u_32(width, serializer);
        sse_encode_u_32(height, serializer);
        sse_encode_u_32(frameIndex, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 13)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_list_prim_u_16_strict,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiVideoBuildSynthetic10BitLogFrameSamplesConstMeta,
      argValues: [width, height, frameIndex],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiVideoBuildSynthetic10BitLogFrameSamplesConstMeta =>
      const TaskConstMeta(
        debugName: "build_synthetic_10bit_log_frame_samples",
        argNames: ["width", "height", "frameIndex"],
      );

  @override
  String crateApiVideoBuildVideoRecipeXmpSidecarXml(
      {required String recipeJson,
      required HardwareLogSource logSource,
      required int width,
      required int height,
      required int fps,
      required int bitDepth,
      GpsCoordinates? gps}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_String(recipeJson, serializer);
        sse_encode_hardware_log_source(logSource, serializer);
        sse_encode_u_32(width, serializer);
        sse_encode_u_32(height, serializer);
        sse_encode_u_32(fps, serializer);
        sse_encode_u_8(bitDepth, serializer);
        sse_encode_opt_box_autoadd_gps_coordinates(gps, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 14)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_String,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiVideoBuildVideoRecipeXmpSidecarXmlConstMeta,
      argValues: [recipeJson, logSource, width, height, fps, bitDepth, gps],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiVideoBuildVideoRecipeXmpSidecarXmlConstMeta =>
      const TaskConstMeta(
        debugName: "build_video_recipe_xmp_sidecar_xml",
        argNames: [
          "recipeJson",
          "logSource",
          "width",
          "height",
          "fps",
          "bitDepth",
          "gps"
        ],
      );

  @override
  AwbTelemetry crateApiViewfinderCalculateBmpAwb(
      {required List<int> bmpBytes, required AwbAlgorithm algorithm}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(bmpBytes, serializer);
        sse_encode_awb_algorithm(algorithm, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 15)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_awb_telemetry,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiViewfinderCalculateBmpAwbConstMeta,
      argValues: [bmpBytes, algorithm],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiViewfinderCalculateBmpAwbConstMeta =>
      const TaskConstMeta(
        debugName: "calculate_bmp_awb",
        argNames: ["bmpBytes", "algorithm"],
      );

  @override
  DepthOfFieldZone crateApiViewfinderCalculateDepthOfFieldZoneForSensor(
      {required double focusDistanceM,
      required double apertureFNumber,
      required double focalLengthMm,
      required double sensorWidthMm,
      required double sensorHeightMm}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_f_32(focusDistanceM, serializer);
        sse_encode_f_32(apertureFNumber, serializer);
        sse_encode_f_32(focalLengthMm, serializer);
        sse_encode_f_32(sensorWidthMm, serializer);
        sse_encode_f_32(sensorHeightMm, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 16)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_depth_of_field_zone,
        decodeErrorData: sse_decode_capture_error,
      ),
      constMeta: kCrateApiViewfinderCalculateDepthOfFieldZoneForSensorConstMeta,
      argValues: [
        focusDistanceM,
        apertureFNumber,
        focalLengthMm,
        sensorWidthMm,
        sensorHeightMm
      ],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiViewfinderCalculateDepthOfFieldZoneForSensorConstMeta =>
          const TaskConstMeta(
            debugName: "calculate_depth_of_field_zone_for_sensor",
            argNames: [
              "focusDistanceM",
              "apertureFNumber",
              "focalLengthMm",
              "sensorWidthMm",
              "sensorHeightMm"
            ],
          );

  @override
  AwbTelemetry crateApiViewfinderCalculateFrameAwb(
      {required List<int> rgbBytes,
      required int width,
      required AwbAlgorithm algorithm}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(rgbBytes, serializer);
        sse_encode_u_32(width, serializer);
        sse_encode_awb_algorithm(algorithm, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 17)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_awb_telemetry,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiViewfinderCalculateFrameAwbConstMeta,
      argValues: [rgbBytes, width, algorithm],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiViewfinderCalculateFrameAwbConstMeta =>
      const TaskConstMeta(
        debugName: "calculate_frame_awb",
        argNames: ["rgbBytes", "width", "algorithm"],
      );

  @override
  String crateApiQrAndCardsCanonicalWebStudioUrl() {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 18)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_String,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiQrAndCardsCanonicalWebStudioUrlConstMeta,
      argValues: [],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiQrAndCardsCanonicalWebStudioUrlConstMeta =>
      const TaskConstMeta(
        debugName: "canonical_web_studio_url",
        argNames: [],
      );

  @override
  LensFacing crateApiClassifyWindowsCameraLensFacing({required String name}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_String(name, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 19)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_lens_facing,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiClassifyWindowsCameraLensFacingConstMeta,
      argValues: [name],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiClassifyWindowsCameraLensFacingConstMeta =>
      const TaskConstMeta(
        debugName: "classify_windows_camera_lens_facing",
        argNames: ["name"],
      );

  @override
  FrbPhotoEditDocument crateApiSsotRecipeEditDocApiClearDocumentModifiers(
      {required FrbPhotoEditDocument doc, required bool isStockLocked}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_frb_photo_edit_document(doc, serializer);
        sse_encode_bool(isStockLocked, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 20)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_frb_photo_edit_document,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiSsotRecipeEditDocApiClearDocumentModifiersConstMeta,
      argValues: [doc, isStockLocked],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiSsotRecipeEditDocApiClearDocumentModifiersConstMeta =>
          const TaskConstMeta(
            debugName: "clear_document_modifiers",
            argNames: ["doc", "isStockLocked"],
          );

  @override
  bool crateApiDngPreviewSessionCloseDngPreviewSession(
      {required BigInt sessionId}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_u_64(sessionId, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 21)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_bool,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiDngPreviewSessionCloseDngPreviewSessionConstMeta,
      argValues: [sessionId],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiDngPreviewSessionCloseDngPreviewSessionConstMeta =>
      const TaskConstMeta(
        debugName: "close_dng_preview_session",
        argNames: ["sessionId"],
      );

  @override
  FilmRecipe crateApiSsotRecipeEditDocApiCompilePhotoEditDocument(
      {required FrbPhotoEditDocument doc}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_frb_photo_edit_document(doc, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 22)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_film_recipe,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiSsotRecipeEditDocApiCompilePhotoEditDocumentConstMeta,
      argValues: [doc],
      apiImpl: this,
    ));
  }

  TaskConstMeta
      get kCrateApiSsotRecipeEditDocApiCompilePhotoEditDocumentConstMeta =>
          const TaskConstMeta(
            debugName: "compile_photo_edit_document",
            argNames: ["doc"],
          );

  @override
  DevelopedPhotoResult crateApiCaptureCompositeAndDevelopFrames(
      {required CompositeFramesRequest request}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_box_autoadd_composite_frames_request(request, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 23)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_developed_photo_result,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiCaptureCompositeAndDevelopFramesConstMeta,
      argValues: [request],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiCaptureCompositeAndDevelopFramesConstMeta =>
      const TaskConstMeta(
        debugName: "composite_and_develop_frames",
        argNames: ["request"],
      );

  @override
  Future<ArchivalDngReport> crateApiCaptureCompressDngArchivalLossless(
      {required String path}) {
    return handler.executeNormal(NormalTask(
      callFfi: (port_) {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_String(path, serializer);
        pdeCallFfi(generalizedFrbRustBinding, serializer,
            funcId: 24, port: port_);
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_archival_dng_report,
        decodeErrorData: sse_decode_capture_error,
      ),
      constMeta: kCrateApiCaptureCompressDngArchivalLosslessConstMeta,
      argValues: [path],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiCaptureCompressDngArchivalLosslessConstMeta =>
      const TaskConstMeta(
        debugName: "compress_dng_archival_lossless",
        argNames: ["path"],
      );

  @override
  RangefinderPatchState crateApiViewfinderComputeBmpRangefinderPatch(
      {required List<int> bmpBytes,
      required double prevPeakSharpness,
      required double prevSharpness,
      required double dialDeltaM}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(bmpBytes, serializer);
        sse_encode_f_32(prevPeakSharpness, serializer);
        sse_encode_f_32(prevSharpness, serializer);
        sse_encode_f_32(dialDeltaM, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 25)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_rangefinder_patch_state,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiViewfinderComputeBmpRangefinderPatchConstMeta,
      argValues: [bmpBytes, prevPeakSharpness, prevSharpness, dialDeltaM],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiViewfinderComputeBmpRangefinderPatchConstMeta =>
      const TaskConstMeta(
        debugName: "compute_bmp_rangefinder_patch",
        argNames: [
          "bmpBytes",
          "prevPeakSharpness",
          "prevSharpness",
          "dialDeltaM"
        ],
      );

  @override
  FrameScopes crateApiViewfinderComputeBmpScopes(
      {required List<int> bmpBytes, required AwbAlgorithm algorithm}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(bmpBytes, serializer);
        sse_encode_awb_algorithm(algorithm, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 26)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_frame_scopes,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiViewfinderComputeBmpScopesConstMeta,
      argValues: [bmpBytes, algorithm],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiViewfinderComputeBmpScopesConstMeta =>
      const TaskConstMeta(
        debugName: "compute_bmp_scopes",
        argNames: ["bmpBytes", "algorithm"],
      );

  @override
  double? crateApiViewfinderComputeHistogramLumaStdIre(
      {required List<int> lumaHistogram}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_32_loose(lumaHistogram, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 27)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_opt_box_autoadd_f_32,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiViewfinderComputeHistogramLumaStdIreConstMeta,
      argValues: [lumaHistogram],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiViewfinderComputeHistogramLumaStdIreConstMeta =>
      const TaskConstMeta(
        debugName: "compute_histogram_luma_std_ire",
        argNames: ["lumaHistogram"],
      );

  @override
  FrameScopes crateApiViewfinderComputeLiveScopes(
      {required List<int> rgbBytes,
      required int width,
      required int height,
      required AwbAlgorithm awbAlgorithm}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(rgbBytes, serializer);
        sse_encode_u_32(width, serializer);
        sse_encode_u_32(height, serializer);
        sse_encode_awb_algorithm(awbAlgorithm, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 28)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_frame_scopes,
        decodeErrorData: sse_decode_String,
      ),
      constMeta: kCrateApiViewfinderComputeLiveScopesConstMeta,
      argValues: [rgbBytes, width, height, awbAlgorithm],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiViewfinderComputeLiveScopesConstMeta =>
      const TaskConstMeta(
        debugName: "compute_live_scopes",
        argNames: ["rgbBytes", "width", "height", "awbAlgorithm"],
      );

  @override
  RangefinderPatchState crateApiViewfinderComputeRangefinderPatch(
      {required List<int> rgb,
      required int width,
      required int height,
      required double prevPeakSharpness,
      required double prevSharpness,
      required double dialDeltaM}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(rgb, serializer);
        sse_encode_u_32(width, serializer);
        sse_encode_u_32(height, serializer);
        sse_encode_f_32(prevPeakSharpness, serializer);
        sse_encode_f_32(prevSharpness, serializer);
        sse_encode_f_32(dialDeltaM, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 29)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_rangefinder_patch_state,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiViewfinderComputeRangefinderPatchConstMeta,
      argValues: [
        rgb,
        width,
        height,
        prevPeakSharpness,
        prevSharpness,
        dialDeltaM
      ],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiViewfinderComputeRangefinderPatchConstMeta =>
      const TaskConstMeta(
        debugName: "compute_rangefinder_patch",
        argNames: [
          "rgb",
          "width",
          "height",
          "prevPeakSharpness",
          "prevSharpness",
          "dialDeltaM"
        ],
      );

  @override
  FrameScopes? crateApiViewfinderComputeScopesFromEncodedBytes(
      {required List<int> encodedBytes, required AwbAlgorithm awbAlgorithm}) {
    return handler.executeSync(SyncTask(
      callFfi: () {
        final serializer = SseSerializer(generalizedFrbRustBinding);
        sse_encode_list_prim_u_8_loose(encodedBytes, serializer);
        sse_encode_awb_algorithm(awbAlgorithm, serializer);
        return pdeCallFfi(generalizedFrbRustBinding, serializer, funcId: 30)!;
      },
      codec: SseCodec(
        decodeSuccessData: sse_decode_opt_box_autoadd_frame_scopes,
        decodeErrorData: null,
      ),
      constMeta: kCrateApiViewfinderComputeScopesFromEncodedBytesConstMeta,
      argValues: [encodedBytes, awbAlgorithm],
      apiImpl: this,
    ));
  }

  TaskConstMeta get kCrateApiViewfinderComputeScopesFromEncodedBytesConstMeta =>
      const TaskConstMeta(
        debugName: "compute_scopes_from_encoded_bytes",
        argNames: ["encodedBytes", "awbAlgorithm"],
      );
}
