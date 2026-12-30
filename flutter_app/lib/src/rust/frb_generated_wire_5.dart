// GENERATED PART FILE - DO NOT EDIT
// ignore_for_file: unused_import, unused_element, unnecessary_import, duplicate_ignore, invalid_use_of_internal_member, annotate_overrides, non_constant_identifier_names, curly_braces_in_flow_control_structures, prefer_const_literals_to_create_immutables, unused_field

part of 'frb_generated.dart';

abstract class RustLibApiImplWire5 extends RustLibApiImplWire4
    implements RustLibApi {
  RustLibApiImplWire5({
    required super.handler,
    required super.wire,
    required super.generalizedFrbRustBinding,
    required super.portManager,
  });

  @override
  List<LensRoute> crateApiCapturePlanFocalStops({
    required List<PhysicalCamera> cameras,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_list_physical_camera(cameras, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 117,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_list_lens_route,
          decodeErrorData: sse_decode_capture_error,
        ),
        constMeta: kCrateApiCapturePlanFocalStopsConstMeta,
        argValues: [cameras],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiCapturePlanFocalStopsConstMeta =>
      const TaskConstMeta(debugName: "plan_focal_stops", argNames: ["cameras"]);

  @override
  String crateApiQrAndCardsPreferredRecipeShareUrl({
    required FilmRecipe recipe,
    String? webBaseUrl,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_box_autoadd_film_recipe(recipe, serializer);
          sse_encode_opt_String(webBaseUrl, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 118,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_String,
          decodeErrorData: sse_decode_String,
        ),
        constMeta: kCrateApiQrAndCardsPreferredRecipeShareUrlConstMeta,
        argValues: [recipe, webBaseUrl],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiQrAndCardsPreferredRecipeShareUrlConstMeta =>
      const TaskConstMeta(
        debugName: "preferred_recipe_share_url",
        argNames: ["recipe", "webBaseUrl"],
      );

  @override
  Uint8List crateApiCaptureMetadataEditReStampDngMetadata({
    required List<int> dngBytes,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    GpsCoordinates? gps,
    String? userCaption,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_list_prim_u_8_loose(dngBytes, serializer);
          sse_encode_box_autoadd_film_recipe(recipe, serializer);
          sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
          sse_encode_opt_box_autoadd_gps_coordinates(gps, serializer);
          sse_encode_opt_String(userCaption, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 119,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_list_prim_u_8_strict,
          decodeErrorData: sse_decode_String,
        ),
        constMeta: kCrateApiCaptureMetadataEditReStampDngMetadataConstMeta,
        argValues: [dngBytes, recipe, stockId, gps, userCaption],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiCaptureMetadataEditReStampDngMetadataConstMeta =>
      const TaskConstMeta(
        debugName: "re_stamp_dng_metadata",
        argNames: ["dngBytes", "recipe", "stockId", "gps", "userCaption"],
      );

  @override
  Uint8List crateApiCaptureMetadataEditReStampDngMetadataWithTimestamp({
    required List<int> dngBytes,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    GpsCoordinates? gps,
    String? userCaption,
    CaptureTimestamp? captureTimestamp,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_list_prim_u_8_loose(dngBytes, serializer);
          sse_encode_box_autoadd_film_recipe(recipe, serializer);
          sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
          sse_encode_opt_box_autoadd_gps_coordinates(gps, serializer);
          sse_encode_opt_String(userCaption, serializer);
          sse_encode_opt_box_autoadd_capture_timestamp(
            captureTimestamp,
            serializer,
          );
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 120,
          )!;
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
          captureTimestamp,
        ],
        apiImpl: this,
      ),
    );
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
          "captureTimestamp",
        ],
      );

  @override
  Uint8List crateApiCaptureMetadataEditReStampEncodedPhotoMetadata({
    required List<int> encodedBytes,
    required PhotoMetadataRestampRequest request,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_list_prim_u_8_loose(encodedBytes, serializer);
          sse_encode_box_autoadd_photo_metadata_restamp_request(
            request,
            serializer,
          );
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 121,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_list_prim_u_8_strict,
          decodeErrorData: sse_decode_String,
        ),
        constMeta:
            kCrateApiCaptureMetadataEditReStampEncodedPhotoMetadataConstMeta,
        argValues: [encodedBytes, request],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiCaptureMetadataEditReStampEncodedPhotoMetadataConstMeta =>
      const TaskConstMeta(
        debugName: "re_stamp_encoded_photo_metadata",
        argNames: ["encodedBytes", "request"],
      );

  @override
  FrbPhotoEditDocument crateApiSsotRecipeEditDocApiRemoveDocumentModifier({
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
            funcId: 122,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_frb_photo_edit_document,
          decodeErrorData: sse_decode_String,
        ),
        constMeta: kCrateApiSsotRecipeEditDocApiRemoveDocumentModifierConstMeta,
        argValues: [doc, id, isStockLocked],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiSsotRecipeEditDocApiRemoveDocumentModifierConstMeta =>
      const TaskConstMeta(
        debugName: "remove_document_modifier",
        argNames: ["doc", "id", "isStockLocked"],
      );

  @override
  LoupeRoiCropResult crateApiLoupeRoiRenderDngFullResRoiCropBmp({
    required List<int> dngBytes,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    required double normX,
    required double normY,
    required int outWidth,
    required int outHeight,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_list_prim_u_8_loose(dngBytes, serializer);
          sse_encode_box_autoadd_film_recipe(recipe, serializer);
          sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
          sse_encode_f_32(normX, serializer);
          sse_encode_f_32(normY, serializer);
          sse_encode_u_32(outWidth, serializer);
          sse_encode_u_32(outHeight, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 123,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_loupe_roi_crop_result,
          decodeErrorData: sse_decode_String,
        ),
        constMeta: kCrateApiLoupeRoiRenderDngFullResRoiCropBmpConstMeta,
        argValues: [
          dngBytes,
          recipe,
          stockId,
          normX,
          normY,
          outWidth,
          outHeight,
        ],
        apiImpl: this,
      ),
    );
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
          "outHeight",
        ],
      );

  @override
  LoupeRoiCropResult crateApiLoupeRoiRenderEncodedPhotoRoiCropBmp({
    required List<int> encodedBytes,
    required double normX,
    required double normY,
    required int outWidth,
    required int outHeight,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_list_prim_u_8_loose(encodedBytes, serializer);
          sse_encode_f_32(normX, serializer);
          sse_encode_f_32(normY, serializer);
          sse_encode_u_32(outWidth, serializer);
          sse_encode_u_32(outHeight, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 124,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_loupe_roi_crop_result,
          decodeErrorData: sse_decode_String,
        ),
        constMeta: kCrateApiLoupeRoiRenderEncodedPhotoRoiCropBmpConstMeta,
        argValues: [encodedBytes, normX, normY, outWidth, outHeight],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiLoupeRoiRenderEncodedPhotoRoiCropBmpConstMeta =>
      const TaskConstMeta(
        debugName: "render_encoded_photo_roi_crop_bmp",
        argNames: ["encodedBytes", "normX", "normY", "outWidth", "outHeight"],
      );

  @override
  Uint8List crateApiFramingAndLimitsRenderFramedJpeg({
    required List<int> jpegBytes,
    required PhotoFrameSpec spec,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    required int jpegQuality,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_list_prim_u_8_loose(jpegBytes, serializer);
          sse_encode_box_autoadd_photo_frame_spec(spec, serializer);
          sse_encode_box_autoadd_film_recipe(recipe, serializer);
          sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
          sse_encode_u_8(jpegQuality, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 125,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_list_prim_u_8_strict,
          decodeErrorData: sse_decode_capture_error,
        ),
        constMeta: kCrateApiFramingAndLimitsRenderFramedJpegConstMeta,
        argValues: [jpegBytes, spec, recipe, stockId, jpegQuality],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiFramingAndLimitsRenderFramedJpegConstMeta =>
      const TaskConstMeta(
        debugName: "render_framed_jpeg",
        argNames: ["jpegBytes", "spec", "recipe", "stockId", "jpegQuality"],
      );

  @override
  Uint8List crateApiFramingAndLimitsRenderFramedPhoto({
    required List<int> photoBytes,
    required PhotoFrameSpec spec,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    required PhotoDeliveryFormat format,
    required int quality,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_list_prim_u_8_loose(photoBytes, serializer);
          sse_encode_box_autoadd_photo_frame_spec(spec, serializer);
          sse_encode_box_autoadd_film_recipe(recipe, serializer);
          sse_encode_opt_box_autoadd_film_stock_id(stockId, serializer);
          sse_encode_photo_delivery_format(format, serializer);
          sse_encode_u_8(quality, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 126,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_list_prim_u_8_strict,
          decodeErrorData: sse_decode_capture_error,
        ),
        constMeta: kCrateApiFramingAndLimitsRenderFramedPhotoConstMeta,
        argValues: [photoBytes, spec, recipe, stockId, format, quality],
        apiImpl: this,
      ),
    );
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
          "quality",
        ],
      );

  @override
  Uint8List crateApiFramingAndLimitsRenderFramedPreviewBmp({
    required List<int> previewBytes,
    required PhotoFrameSpec spec,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_list_prim_u_8_loose(previewBytes, serializer);
          sse_encode_box_autoadd_photo_frame_spec(spec, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 127,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_list_prim_u_8_strict,
          decodeErrorData: sse_decode_capture_error,
        ),
        constMeta: kCrateApiFramingAndLimitsRenderFramedPreviewBmpConstMeta,
        argValues: [previewBytes, spec],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiFramingAndLimitsRenderFramedPreviewBmpConstMeta =>
      const TaskConstMeta(
        debugName: "render_framed_preview_bmp",
        argNames: ["previewBytes", "spec"],
      );

  @override
  LiveViewfinderFrame crateApiViewfinderRenderLiveViewfinderFrame({
    required LiveViewfinderFrameRequest request,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_box_autoadd_live_viewfinder_frame_request(
            request,
            serializer,
          );
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 128,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_live_viewfinder_frame,
          decodeErrorData: sse_decode_String,
        ),
        constMeta: kCrateApiViewfinderRenderLiveViewfinderFrameConstMeta,
        argValues: [request],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiViewfinderRenderLiveViewfinderFrameConstMeta =>
      const TaskConstMeta(
        debugName: "render_live_viewfinder_frame",
        argNames: ["request"],
      );

  @override
  Uint8List crateApiQrAndCardsRenderRecipeQrCardPng({
    required FilmRecipe recipe,
    Uint8List? samplePhotoBytes,
    required String shareUrl,
    required RecipeQrCardStyle style,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_box_autoadd_film_recipe(recipe, serializer);
          sse_encode_opt_list_prim_u_8_strict(samplePhotoBytes, serializer);
          sse_encode_String(shareUrl, serializer);
          sse_encode_recipe_qr_card_style(style, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 129,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_list_prim_u_8_strict,
          decodeErrorData: sse_decode_capture_error,
        ),
        constMeta: kCrateApiQrAndCardsRenderRecipeQrCardPngConstMeta,
        argValues: [recipe, samplePhotoBytes, shareUrl, style],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiQrAndCardsRenderRecipeQrCardPngConstMeta =>
      const TaskConstMeta(
        debugName: "render_recipe_qr_card_png",
        argNames: ["recipe", "samplePhotoBytes", "shareUrl", "style"],
      );

  @override
  List<StockCatalogThumbnail> crateApiQrAndCardsRenderStockCatalogThumbnails({
    required List<int> sourceImageBytes,
    required List<FilmRecipe> customRecipes,
    required int maxEdgePx,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_list_prim_u_8_loose(sourceImageBytes, serializer);
          sse_encode_list_film_recipe(customRecipes, serializer);
          sse_encode_u_32(maxEdgePx, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 130,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_list_stock_catalog_thumbnail,
          decodeErrorData: sse_decode_capture_error,
        ),
        constMeta: kCrateApiQrAndCardsRenderStockCatalogThumbnailsConstMeta,
        argValues: [sourceImageBytes, customRecipes, maxEdgePx],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiQrAndCardsRenderStockCatalogThumbnailsConstMeta =>
      const TaskConstMeta(
        debugName: "render_stock_catalog_thumbnails",
        argNames: ["sourceImageBytes", "customRecipes", "maxEdgePx"],
      );

  @override
  FrbPhotoEditDocument crateApiSsotRecipeEditDocApiReorderDocumentModifier({
    required FrbPhotoEditDocument doc,
    required BigInt fromIndex,
    required BigInt toIndex,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_box_autoadd_frb_photo_edit_document(doc, serializer);
          sse_encode_usize(fromIndex, serializer);
          sse_encode_usize(toIndex, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 131,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_frb_photo_edit_document,
          decodeErrorData: null,
        ),
        constMeta:
            kCrateApiSsotRecipeEditDocApiReorderDocumentModifierConstMeta,
        argValues: [doc, fromIndex, toIndex],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiSsotRecipeEditDocApiReorderDocumentModifierConstMeta =>
      const TaskConstMeta(
        debugName: "reorder_document_modifier",
        argNames: ["doc", "fromIndex", "toIndex"],
      );

  @override
  void crateApiViewfinderResetAfSubjectTracker() {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 132,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_unit,
          decodeErrorData: null,
        ),
        constMeta: kCrateApiViewfinderResetAfSubjectTrackerConstMeta,
        argValues: [],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiViewfinderResetAfSubjectTrackerConstMeta =>
      const TaskConstMeta(debugName: "reset_af_subject_tracker", argNames: []);

  @override
  CloseFocusHandoffResult? crateApiSsotCameraResolveCloseFocusHandoff({
    required CloseFocusHandoffRequest request,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_box_autoadd_close_focus_handoff_request(
            request,
            serializer,
          );
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 133,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData:
              sse_decode_opt_box_autoadd_close_focus_handoff_result,
          decodeErrorData: null,
        ),
        constMeta: kCrateApiSsotCameraResolveCloseFocusHandoffConstMeta,
        argValues: [request],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiSsotCameraResolveCloseFocusHandoffConstMeta =>
      const TaskConstMeta(
        debugName: "resolve_close_focus_handoff",
        argNames: ["request"],
      );

  @override
  AutoExposureLimits crateApiFramingAndLimitsResolveExposurePriorityLimits({
    required ExposureControlMode mode,
    required double lockedShutterS,
    required int lockedIso,
    required AutoExposureLimits guardrails,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_exposure_control_mode(mode, serializer);
          sse_encode_f_64(lockedShutterS, serializer);
          sse_encode_u_32(lockedIso, serializer);
          sse_encode_box_autoadd_auto_exposure_limits(guardrails, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 134,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_auto_exposure_limits,
          decodeErrorData: null,
        ),
        constMeta:
            kCrateApiFramingAndLimitsResolveExposurePriorityLimitsConstMeta,
        argValues: [mode, lockedShutterS, lockedIso, guardrails],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiFramingAndLimitsResolveExposurePriorityLimitsConstMeta =>
      const TaskConstMeta(
        debugName: "resolve_exposure_priority_limits",
        argNames: ["mode", "lockedShutterS", "lockedIso", "guardrails"],
      );

  @override
  (int, int) crateApiSsotRecipeResolveInteractiveLodPreviewDims({
    required int fullWidth,
    required int fullHeight,
    required FrbInteractiveLodMode mode,
    required int targetMaxEdge,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_u_32(fullWidth, serializer);
          sse_encode_u_32(fullHeight, serializer);
          sse_encode_box_autoadd_frb_interactive_lod_mode(mode, serializer);
          sse_encode_u_32(targetMaxEdge, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 135,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_record_u_32_u_32,
          decodeErrorData: null,
        ),
        constMeta: kCrateApiSsotRecipeResolveInteractiveLodPreviewDimsConstMeta,
        argValues: [fullWidth, fullHeight, mode, targetMaxEdge],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiSsotRecipeResolveInteractiveLodPreviewDimsConstMeta =>
      const TaskConstMeta(
        debugName: "resolve_interactive_lod_preview_dims",
        argNames: ["fullWidth", "fullHeight", "mode", "targetMaxEdge"],
      );

  @override
  LensRoute? crateApiCaptureRouteLens({
    required double targetFocalMm,
    required List<PhysicalCamera> cameras,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_f_32(targetFocalMm, serializer);
          sse_encode_list_physical_camera(cameras, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 136,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_opt_box_autoadd_lens_route,
          decodeErrorData: sse_decode_capture_error,
        ),
        constMeta: kCrateApiCaptureRouteLensConstMeta,
        argValues: [targetFocalMm, cameras],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiCaptureRouteLensConstMeta => const TaskConstMeta(
    debugName: "route_lens",
    argNames: ["targetFocalMm", "cameras"],
  );

  @override
  Future<PhotoAutoSolveOutcome> crateApiSsotRecipeEditDocApiRunPhotoAutoSolve({
    required AutoSolveKind kind,
    required FrbPhotoEditDocument doc,
    required List<int> photoBytes,
    required int iso,
    Uint8List? optionalDngBytes,
  }) {
    return handler.executeNormal(
      NormalTask(
        callFfi: (port_) {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_auto_solve_kind(kind, serializer);
          sse_encode_box_autoadd_frb_photo_edit_document(doc, serializer);
          sse_encode_list_prim_u_8_loose(photoBytes, serializer);
          sse_encode_u_32(iso, serializer);
          sse_encode_opt_list_prim_u_8_strict(optionalDngBytes, serializer);
          pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 137,
            port: port_,
          );
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_photo_auto_solve_outcome,
          decodeErrorData: sse_decode_String,
        ),
        constMeta: kCrateApiSsotRecipeEditDocApiRunPhotoAutoSolveConstMeta,
        argValues: [kind, doc, photoBytes, iso, optionalDngBytes],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiSsotRecipeEditDocApiRunPhotoAutoSolveConstMeta =>
      const TaskConstMeta(
        debugName: "run_photo_auto_solve",
        argNames: ["kind", "doc", "photoBytes", "iso", "optionalDngBytes"],
      );

  @override
  Future<PhotoAutoSolveOutcome>
  crateApiSsotRecipeEditDocApiRunVideoClipAutoSolve({
    required AutoSolveKind kind,
    required FrbPhotoEditDocument doc,
    required List<Uint8List> encodedFrames,
    required int iso,
  }) {
    return handler.executeNormal(
      NormalTask(
        callFfi: (port_) {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_auto_solve_kind(kind, serializer);
          sse_encode_box_autoadd_frb_photo_edit_document(doc, serializer);
          sse_encode_list_list_prim_u_8_strict(encodedFrames, serializer);
          sse_encode_u_32(iso, serializer);
          pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 138,
            port: port_,
          );
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_photo_auto_solve_outcome,
          decodeErrorData: sse_decode_String,
        ),
        constMeta: kCrateApiSsotRecipeEditDocApiRunVideoClipAutoSolveConstMeta,
        argValues: [kind, doc, encodedFrames, iso],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta
  get kCrateApiSsotRecipeEditDocApiRunVideoClipAutoSolveConstMeta =>
      const TaskConstMeta(
        debugName: "run_video_clip_auto_solve",
        argNames: ["kind", "doc", "encodedFrames", "iso"],
      );

  @override
  Float32List crateApiSsotRecipeSampleFreeformSplineCurve({
    required List<SplineControlPoint> points,
    required int sampleCount,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_list_spline_control_point(points, serializer);
          sse_encode_u_32(sampleCount, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 139,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_list_prim_f_32_strict,
          decodeErrorData: null,
        ),
        constMeta: kCrateApiSsotRecipeSampleFreeformSplineCurveConstMeta,
        argValues: [points, sampleCount],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiSsotRecipeSampleFreeformSplineCurveConstMeta =>
      const TaskConstMeta(
        debugName: "sample_freeform_spline_curve",
        argNames: ["points", "sampleCount"],
      );

  @override
  SampledPhotoColor crateApiGradingToolsSamplePhotoColorAndWb({
    required List<int> photoBytes,
    required double normX,
    required double normY,
    required double sampleRadiusNorm,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_list_prim_u_8_loose(photoBytes, serializer);
          sse_encode_f_32(normX, serializer);
          sse_encode_f_32(normY, serializer);
          sse_encode_f_32(sampleRadiusNorm, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 140,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_sampled_photo_color,
          decodeErrorData: sse_decode_String,
        ),
        constMeta: kCrateApiGradingToolsSamplePhotoColorAndWbConstMeta,
        argValues: [photoBytes, normX, normY, sampleRadiusNorm],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiGradingToolsSamplePhotoColorAndWbConstMeta =>
      const TaskConstMeta(
        debugName: "sample_photo_color_and_wb",
        argNames: ["photoBytes", "normX", "normY", "sampleRadiusNorm"],
      );

  @override
  double crateApiViewfinderSampleSyntheticSceneDepthM({
    required SyntheticScenePreset scene,
    required double uNorm,
    required double vNorm,
  }) {
    return handler.executeSync(
      SyncTask(
        callFfi: () {
          final serializer = SseSerializer(generalizedFrbRustBinding);
          sse_encode_synthetic_scene_preset(scene, serializer);
          sse_encode_f_32(uNorm, serializer);
          sse_encode_f_32(vNorm, serializer);
          return pdeCallFfi(
            generalizedFrbRustBinding,
            serializer,
            funcId: 141,
          )!;
        },
        codec: SseCodec(
          decodeSuccessData: sse_decode_f_32,
          decodeErrorData: null,
        ),
        constMeta: kCrateApiViewfinderSampleSyntheticSceneDepthMConstMeta,
        argValues: [scene, uNorm, vNorm],
        apiImpl: this,
      ),
    );
  }

  TaskConstMeta get kCrateApiViewfinderSampleSyntheticSceneDepthMConstMeta =>
      const TaskConstMeta(
        debugName: "sample_synthetic_scene_depth_m",
        argNames: ["scene", "uNorm", "vNorm"],
      );
}
