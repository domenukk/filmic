// GENERATED PART FILE - DO NOT EDIT
// ignore_for_file: unused_import, unused_element, unnecessary_import, duplicate_ignore, invalid_use_of_internal_member, annotate_overrides, non_constant_identifier_names, curly_braces_in_flow_control_structures, prefer_const_literals_to_create_immutables, unused_field

part of 'frb_generated.dart';

abstract class RustLibApiWire extends BaseApi {
  List<FrbVideoGradeKeyframe>
  crateApiSsotRecipeEditDocApiApplyClipLayerChangeToVideoKeyframes({
    required List<FrbVideoGradeKeyframe> keyframes,
    FilmRecipe? newStockRecipe,
    required List<FrbRecipeModifier> modifiersToApply,
    required List<ModifierKind> removedModifierKinds,
  });

  FilmRecipe crateApiSsotRecipeApplyFilmPushPullStops({
    required FilmRecipe recipe,
    required double deltaStops,
  });

  FilmRecipe crateApiSsotRecipeApplyFilmSimPreservingRawDevelop({
    required FilmRecipe filmSim,
    required FilmRecipe rawState,
  });

  FrbPhotoEditDocument crateApiSsotRecipeEditDocApiApplyFilterStackToDocument({
    required FrbPhotoEditDocument doc,
    required FrbSavedFilterStackDocument stack,
    required bool append,
    required bool isStockLocked,
  });

  FilmRecipe crateApiSsotRecipeApplyInteractiveLodMode({
    required FilmRecipe recipe,
    required FrbInteractiveLodMode mode,
  });

  FilmRecipe crateApiSsotRecipeApplyMonoContrastFilterPreservingMatrix({
    required FilmRecipe recipe,
    required MonoContrastFilter filter,
    required List<double> baselineColorMatrix,
  });

  FilmRecipe crateApiCaptureApplyRollCharacter({
    required FilmRecipe base,
    required RollCharacter character,
    required int frameIndexOneBased,
  });

  FilmRecipe crateApiFramingAndLimitsApplySoftwareManualExposure({
    required FilmRecipe target,
    required bool hwHandlesShutter,
    required bool hwHandlesIso,
    required int nativeStockIso,
    required double shutterSpeedS,
  });

  String crateApiBlendCubeLutTextStrength({
    required String cubeText,
    required double strength,
  });

  Uint8List crateApiVideoBuild10BitMp4ColrBox({
    required HardwareLogSource source,
    required int bitDepth,
  });

  DevelopedFrameManifest crateApiManifestBuildDevelopedFrameManifest({
    required int width,
    required int height,
    required String executionBackend,
    required double processingTimeMs,
    required FrameScopes scopes,
    RawMetadataInfo? rawMetadata,
    GpsCoordinates? gps,
  });

  Uint8List crateApiVideoBuildMinimalMp4Container({
    required int width,
    required int height,
    required int fps,
    required int durationMs,
    required int orientationDegrees,
    Uint8List? colrBoxBytes,
    required String payloadTag,
  });

  Uint16List crateApiVideoBuildSynthetic10BitLogFrameSamples({
    required int width,
    required int height,
    required int frameIndex,
  });

  String crateApiVideoBuildVideoRecipeXmpSidecarXml({
    required String recipeJson,
    required HardwareLogSource logSource,
    required int width,
    required int height,
    required int fps,
    required int bitDepth,
    GpsCoordinates? gps,
  });

  AwbTelemetry crateApiViewfinderCalculateBmpAwb({
    required List<int> bmpBytes,
    required AwbAlgorithm algorithm,
  });

  DepthOfFieldZone crateApiViewfinderCalculateDepthOfFieldZoneForSensor({
    required double focusDistanceM,
    required double apertureFNumber,
    required double focalLengthMm,
    required double sensorWidthMm,
    required double sensorHeightMm,
  });

  AwbTelemetry crateApiViewfinderCalculateFrameAwb({
    required List<int> rgbBytes,
    required int width,
    required AwbAlgorithm algorithm,
  });

  String crateApiQrAndCardsCanonicalWebStudioUrl();

  LensFacing crateApiClassifyWindowsCameraLensFacing({required String name});

  FrbPhotoEditDocument crateApiSsotRecipeEditDocApiClearDocumentModifiers({
    required FrbPhotoEditDocument doc,
    required bool isStockLocked,
  });

  bool crateApiDngPreviewSessionCloseDngPreviewSession({
    required BigInt sessionId,
  });

  FilmRecipe crateApiSsotRecipeEditDocApiCompilePhotoEditDocument({
    required FrbPhotoEditDocument doc,
  });

  DevelopedPhotoResult crateApiCaptureCompositeAndDevelopFrames({
    required CompositeFramesRequest request,
  });

  Future<ArchivalDngReport> crateApiCaptureCompressDngArchivalLossless({
    required String path,
  });

  RangefinderPatchState crateApiViewfinderComputeBmpRangefinderPatch({
    required List<int> bmpBytes,
    required double prevPeakSharpness,
    required double prevSharpness,
    required double dialDeltaM,
  });

  FrameScopes crateApiViewfinderComputeBmpScopes({
    required List<int> bmpBytes,
    required AwbAlgorithm algorithm,
  });

  double? crateApiViewfinderComputeHistogramLumaStdIre({
    required List<int> lumaHistogram,
  });

  FrameScopes crateApiViewfinderComputeLiveScopes({
    required List<int> rgbBytes,
    required int width,
    required int height,
    required AwbAlgorithm awbAlgorithm,
  });

  RangefinderPatchState crateApiViewfinderComputeRangefinderPatch({
    required List<int> rgb,
    required int width,
    required int height,
    required double prevPeakSharpness,
    required double prevSharpness,
    required double dialDeltaM,
  });

  FrameScopes? crateApiViewfinderComputeScopesFromEncodedBytes({
    required List<int> encodedBytes,
    required AwbAlgorithm awbAlgorithm,
  });

  double crateApiViewfinderComputeSpotMeterExposureEv({
    required List<int> rgbBytes,
    required int width,
    required int height,
    required double normX,
    required double normY,
    required double radiusNorm,
  });

  ThinLensDofResult crateApiSsotCameraComputeThinLensDof({
    required double focalLengthMm,
    required double apertureFNumber,
    required double focusDistanceM,
    required double sensorWidthMm,
    required double sensorHeightMm,
  });

  void crateApiGpuCacheConfigureGpuCacheDir({required String dir});

  FrbRecipeModifier crateApiSsotRecipeEditDocApiCreateDefaultModifierForKind({
    required ModifierKind kind,
  });

  FrbPhotoEditDocument
  crateApiSsotRecipeEditDocApiCycleDocumentModifierBlendMode({
    required FrbPhotoEditDocument doc,
    required BigInt id,
    required bool isStockLocked,
  });

  Uint16List crateApiVideoDecodeBmpTo10BitLogFramePacked({
    required List<int> bmpBytes,
  });

  DecodedRgbBmpFrame crateApiVideoDecodeBmpToRgb8Frame({
    required List<int> bmpBytes,
  });

  DevelopedFrameManifest crateApiManifestDecodeDevelopedFrameManifest({
    required String json,
  });

  FilmRecipe crateApiDecodeRecipeDeepLink({required String url});

  FrbPhotoEditDocument
  crateApiSsotRecipeEditDocApiDecomposeRecipeToEditDocument({
    required FilmRecipe recipe,
  });

  int crateApiVideoDefault180DegreeShutterForFps({required int fps});

  GpsTaggingMode crateApiCaptureDefaultGpsTaggingMode();

  bool crateApiCaptureMetadataEditDeleteStagedShareFile({
    required String stagedPath,
  });

  String crateApiSsotRecipeDescribeRecipeEditDelta({
    required FilmRecipe previous,
    required FilmRecipe next,
  });

  FilmRecipe crateApiDeserializeRecipeFromJson({required String jsonStr});

  Future<List<SpotHealStroke>> crateApiGradingToolsDetectSensorDustSpots({
    required List<int> photoBytes,
    required List<SpotHealStroke> existingStrokes,
    required int maxNewSpots,
  });

  DevelopedPhotoResult crateApiDevelopBayerRawBytes({
    required List<int> rawBytes,
    required int width,
    required int height,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    required int jpegQuality,
    required bool includeDng,
  });

  DevelopedPhotoResult crateApiDevelopBayerRawBytesWithFormat({
    required BayerRawDevelopInput input,
  });

  Future<DevelopedCaptureFile> crateApiCaptureDevelopCaptureFile({
    required String inputPath,
    required String outputJpegPath,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    required CaptureFinishing finishing,
    required int jpegQuality,
  });

  Future<DeliveredCaptureFile> crateApiCaptureDevelopCaptureFileWithDelivery({
    required String inputPath,
    required String outputPhotoPath,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    required CaptureFinishing finishing,
    required CaptureDeliveryOptions delivery,
  });

  DevelopedPhotoResult crateApiDevelopDngBytes({
    required List<int> dngBytes,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    required int jpegQuality,
  });

  DevelopedPhotoResult crateApiDevelopDngBytesWithFormat({
    required List<int> dngBytes,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    required PhotoDeliveryFormat format,
    required int quality,
  });

  DevelopedPhotoResult crateApiDevelopEncodedImageBytes({
    required List<int> encodedBytes,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    required int jpegQuality,
  });

  DevelopedPhotoResult crateApiDevelopEncodedImageBytesWithFormat({
    required List<int> encodedBytes,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    required PhotoDeliveryFormat format,
    required int quality,
  });

  List<Uint8List> crateApiVideoDevelopLogVideoClipFrames({
    required List<Uint16List> logFrames10Bit,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required HardwareLogSource source,
    FilmStockId? stockId,
  });

  Uint8List crateApiVideoDevelopLogVideoFrame({
    required List<int> logFrame10Bit,
    required int width,
    required int height,
    required FilmRecipe recipe,
    required HardwareLogSource source,
  });

  DevelopedPhotoResult crateApiDevelopRgbImage({
    required List<int> rgbBytes,
    required int width,
    required int height,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    required int jpegQuality,
  });

  TiffOrientation crateApiCaptureDngTiffOrientation({
    required int sensorOrientationDegrees,
    required LensFacing lensFacing,
    required CaptureOrientation captureOrientation,
  });

  String crateApiManifestEncodeDevelopedFrameManifest({
    required DevelopedFrameManifest manifest,
  });

  QrMatrix crateApiQrAndCardsEncodeQrMatrix({required String payload});

  String crateApiEncodeRecipeDeepLink({required FilmRecipe recipe});

  String crateApiEncodeRecipeWebShareUrl({
    required String baseUrl,
    required FilmRecipe recipe,
  });

  Uint8List crateApiVideoEncodeRgb8ToBmpWithOptions({
    required List<int> rgbBytes,
    required int width,
    required int height,
    required bool topDown,
    required int bitsPerPixel,
  });

  Uint8List crateApiVideoEncodeRgbToBmpBytes({
    required List<int> rgbBytes,
    required int width,
    required int height,
  });

  Uint8List crateApiVideoEncodeSolidPosterBmpBytes({
    required int width,
    required int height,
    required int r,
    required int g,
    required int b,
  });

  Future<AutoGeometrySuggestion>
  crateApiGradingToolsEstimateAutoHorizonAndKeystone({
    required List<int> photoBytes,
  });

  AfTrackingUpdate crateApiCaptureEvaluateAfSubjectTracking({
    required List<int> rgbBytes,
    required AfTrackingRequest request,
  });

  HorizonLevelState crateApiCaptureEvaluateHorizonLevel({
    required GravityVector gravity,
    required HorizonLevelState previous,
  });

  double crateApiVideoEvaluateKeyframeEasing({
    required KeyframeEasing easing,
    required double t,
  });

  ToneCurveSamples crateApiEvaluateRecipeToneCurves({
    required FilmRecipe recipe,
    required int numPoints,
  });

  String crateApiCaptureExportAcesCctLookCubeLut({
    required FilmRecipe recipe,
    FilmStockId? stockId,
    required String title,
  });

  FrbLutExportResult crateApiLutExportExportRecipeLutBundle({
    required FrbLutExportRequest request,
  });

  String crateApiVideoExportSrgbRecipeCubeLut({
    required FilmRecipe recipe,
    FilmStockId? stockId,
    required int dimension,
  });

  Uint8List crateApiExportSyntheticRawDng({
    required SyntheticScenePreset scene,
    required int width,
    required int height,
    required int iso,
    required double shutterSpeedS,
    required double focusDistanceM,
  });

  FilmRecipe crateApiSsotRecipeEditDocApiExtractFilmRecipePresetFromDocument({
    required FrbPhotoEditDocument doc,
    required bool includePointColor,
  });

  FilmRecipe crateApiSsotRecipeExtractFilmSimRecipe({
    required FilmRecipe recipe,
  });

  FrbSavedFilterStackDocument
  crateApiSsotRecipeEditDocApiExtractFilterStackFromDocument({
    required FrbPhotoEditDocument doc,
    required String name,
    required String description,
  });

  Future<ExtractedPhotoLook> crateApiGradingToolsExtractLookFromReferencePhoto({
    required List<int> photoBytes,
  });

  String? crateApiCaptureMetadataEditExtractPhotoUserCaption({
    required List<int> photoBytes,
  });

  FilmRecipe crateApiCaptureExtractRecipeFromPhotoBytes({
    required List<int> jpegOrDngBytes,
  });

  EngineStatusInfo crateApiFilmicEngineInfo();

  Future<String> crateApiGradingToolsFitCubeLutFromBeforeAfterPhotos({
    required List<int> beforeBytes,
    required List<int> afterBytes,
    required String title,
  });

  String crateApiCaptureFormatFmcCaptureStem({
    required CaptureTimestamp timestamp,
    required int sequence,
  });

  String crateApiCaptureMetadataEditFormatGpsDms({
    required double latitude,
    required double longitude,
  });

  String crateApiCaptureMetadataEditFormatGpsDmsWithAltitude({
    required double latitude,
    required double longitude,
    double? altitudeM,
  });

  String crateApiCaptureMetadataEditFormatGpsIso6709({
    required double latitude,
    required double longitude,
    double? altitudeM,
  });

  FilmRecipe crateApiGetActiveEngineRecipe();

  FilmRecipe crateApiGetDefaultRecipe();

  List<FilmStockPreset> crateApiGetFilmStockPresets();

  FilmStockPreset crateApiGetPresetById({required FilmStockId stockId});

  DevelopedPhotoResult crateApiDngPreviewSessionGradeDngPreviewSession({
    required BigInt sessionId,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    required int jpegQuality,
  });

  DevelopedPhotoResult crateApiDngPreviewSessionGradeDngPreviewSessionWithLod({
    required BigInt sessionId,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    required int jpegQuality,
    required int scrubMaxLongEdge,
  });

  FilmRecipe crateApiCaptureImportRecipeFromPhotoPath({required String path});

  Uint8List crateApiFramingAndLimitsInjectJpegBorderCommentForFrame({
    required List<int> jpegBytes,
    required String stockName,
    required int rollNumber,
    required String dxFrameLabel,
  });

  EncodedImageHeaderInfo crateApiCaptureMetadataEditInspectEncodedImageHeader({
    required List<int> photoBytes,
  });

  ParsedPhotoExifInfo crateApiCaptureMetadataEditInspectPhotoExif({
    required List<int> photoBytes,
  });

  RawMetadataInfo crateApiInspectRawDngBytes({required List<int> dngBytes});

  FilmRecipe crateApiVideoLerpFilmRecipeWithEasing({
    required FilmRecipe from,
    required FilmRecipe to,
    required double t,
    required KeyframeEasing easing,
  });

  AfTrackingUpdate crateApiViewfinderLockAfSubjectTracker({
    required List<int> rgbBytes,
    required AfSubjectLockRequest request,
  });

  SensorRegion crateApiCaptureMapViewPointToSensor({
    required ViewPoint point,
    required ViewTransform transform,
  });

  Future<DeliveredCaptureFile>
  crateApiCaptureMergeAndDevelopBurstDngFilesWithDelivery({
    required List<String> inputPaths,
    required String outputPhotoPath,
    String? outputDngPath,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    required CaptureFinishing finishing,
    required CaptureDeliveryOptions delivery,
  });

  DevelopedPhotoResult crateApiMergeAndDevelopBurstRaw({
    required List<Uint8List> frames,
    required int width,
    required int height,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    required int jpegQuality,
  });

  DevelopedPhotoResult crateApiMergeAndDevelopBurstRawWithFormat({
    required List<Uint8List> frames,
    required int width,
    required int height,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    required PhotoDeliveryFormat format,
    required int quality,
  });

  FilmRecipe crateApiSsotRecipeEditDocApiMergeRecipesSelective({
    required FilmRecipe target,
    required FilmRecipe source,
    required List<RecipeCopyCategory> categories,
  });

  BoundedExposureResult crateApiFramingAndLimitsMeteredBenchAutoExposure({
    required SyntheticScenePreset scene,
    required double exposureBiasEv,
    required double focalLengthMm,
    required AutoExposureLimits limits,
  });

  double crateApiFramingAndLimitsMultiExposureEvOffset({
    required int frameCount,
    required bool autoEv,
    required MultiExposureBlendMode blendMode,
  });

  double crateApiVideoNextVideoGrainSeed({
    required BigInt baseSeed,
    required BigInt frameIndex,
  });

  DngPreviewSessionInfo crateApiDngPreviewSessionOpenDngPreviewSession({
    required List<int> dngBytes,
    required int maxLongEdge,
    required FilmRecipe recipe,
  });

  CustomLutSummary crateApiParseCustomCubeLut({required String cubeText});

  FrbRecipeModifier crateApiSsotRecipeEditDocApiParseModifierCliSpec({
    required String spec,
  });

  CaptureTimestamp? crateApiCaptureMetadataEditParseUserCaptureTimestamp({
    required String input,
    required int defaultUtcOffsetMinutes,
  });

  GpsCoordinates? crateApiCaptureMetadataEditParseUserGpsCoordinates({
    required String input,
  });

  List<FrbWindowsCameraDevice> crateApiParseWindowsCameraDeviceList({
    required String output,
  });

  List<FrbWindowsCameraFormat> crateApiParseWindowsCameraFormatOptions({
    required String output,
  });

  List<FrbWindowsCameraDevice> crateApiParseWindowsPnpCameraList({
    required String output,
  });

  FinishingPlan crateApiCapturePlanCaptureFraming({
    required int sensorWidth,
    required int sensorHeight,
    required CaptureFinishing finishing,
  });

  List<LensRoute> crateApiCapturePlanFocalStops({
    required List<PhysicalCamera> cameras,
  });

  String crateApiQrAndCardsPreferredRecipeShareUrl({
    required FilmRecipe recipe,
    String? webBaseUrl,
  });

  Uint8List crateApiCaptureMetadataEditReStampDngMetadata({
    required List<int> dngBytes,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    GpsCoordinates? gps,
    String? userCaption,
  });

  Uint8List crateApiCaptureMetadataEditReStampDngMetadataWithTimestamp({
    required List<int> dngBytes,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    GpsCoordinates? gps,
    String? userCaption,
    CaptureTimestamp? captureTimestamp,
  });

  Uint8List crateApiCaptureMetadataEditReStampEncodedPhotoMetadata({
    required List<int> encodedBytes,
    required PhotoMetadataRestampRequest request,
  });

  FrbPhotoEditDocument crateApiSsotRecipeEditDocApiRemoveDocumentModifier({
    required FrbPhotoEditDocument doc,
    required BigInt id,
    required bool isStockLocked,
  });

  LoupeRoiCropResult crateApiLoupeRoiRenderDngFullResRoiCropBmp({
    required List<int> dngBytes,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    required double normX,
    required double normY,
    required int outWidth,
    required int outHeight,
  });

  LoupeRoiCropResult crateApiLoupeRoiRenderEncodedPhotoRoiCropBmp({
    required List<int> encodedBytes,
    required double normX,
    required double normY,
    required int outWidth,
    required int outHeight,
  });

  Uint8List crateApiFramingAndLimitsRenderFramedJpeg({
    required List<int> jpegBytes,
    required PhotoFrameSpec spec,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    required int jpegQuality,
  });

  Uint8List crateApiFramingAndLimitsRenderFramedPhoto({
    required List<int> photoBytes,
    required PhotoFrameSpec spec,
    required FilmRecipe recipe,
    FilmStockId? stockId,
    required PhotoDeliveryFormat format,
    required int quality,
  });

  Uint8List crateApiFramingAndLimitsRenderFramedPreviewBmp({
    required List<int> previewBytes,
    required PhotoFrameSpec spec,
  });

  LiveViewfinderFrame crateApiViewfinderRenderLiveViewfinderFrame({
    required LiveViewfinderFrameRequest request,
  });

  Uint8List crateApiQrAndCardsRenderRecipeQrCardPng({
    required FilmRecipe recipe,
    Uint8List? samplePhotoBytes,
    required String shareUrl,
    required RecipeQrCardStyle style,
  });

  List<StockCatalogThumbnail> crateApiQrAndCardsRenderStockCatalogThumbnails({
    required List<int> sourceImageBytes,
    required List<FilmRecipe> customRecipes,
    required int maxEdgePx,
  });

  FrbPhotoEditDocument crateApiSsotRecipeEditDocApiReorderDocumentModifier({
    required FrbPhotoEditDocument doc,
    required BigInt fromIndex,
    required BigInt toIndex,
  });

  void crateApiViewfinderResetAfSubjectTracker();

  CloseFocusHandoffResult? crateApiSsotCameraResolveCloseFocusHandoff({
    required CloseFocusHandoffRequest request,
  });

  AutoExposureLimits crateApiFramingAndLimitsResolveExposurePriorityLimits({
    required ExposureControlMode mode,
    required double lockedShutterS,
    required int lockedIso,
    required AutoExposureLimits guardrails,
  });

  (int, int) crateApiSsotRecipeResolveInteractiveLodPreviewDims({
    required int fullWidth,
    required int fullHeight,
    required FrbInteractiveLodMode mode,
    required int targetMaxEdge,
  });

  LensRoute? crateApiCaptureRouteLens({
    required double targetFocalMm,
    required List<PhysicalCamera> cameras,
  });

  Future<PhotoAutoSolveOutcome> crateApiSsotRecipeEditDocApiRunPhotoAutoSolve({
    required AutoSolveKind kind,
    required FrbPhotoEditDocument doc,
    required List<int> photoBytes,
    required int iso,
    Uint8List? optionalDngBytes,
  });

  Future<PhotoAutoSolveOutcome>
  crateApiSsotRecipeEditDocApiRunVideoClipAutoSolve({
    required AutoSolveKind kind,
    required FrbPhotoEditDocument doc,
    required List<Uint8List> encodedFrames,
    required int iso,
  });

  Float32List crateApiSsotRecipeSampleFreeformSplineCurve({
    required List<SplineControlPoint> points,
    required int sampleCount,
  });

  SampledPhotoColor crateApiGradingToolsSamplePhotoColorAndWb({
    required List<int> photoBytes,
    required double normX,
    required double normY,
    required double sampleRadiusNorm,
  });

  double crateApiViewfinderSampleSyntheticSceneDepthM({
    required SyntheticScenePreset scene,
    required double uNorm,
    required double vNorm,
  });

  FilmRecipe crateApiSanitizeRecipe({required FilmRecipe recipe});

  String crateApiSsotRecipeEditDocApiSavedFilterStackToJson({
    required FrbSavedFilterStackDocument stack,
  });

  QrScanDetection? crateApiQrAndCardsScanQrFromEncodedImage({
    required List<int> imageBytes,
  });

  QrScanDetection? crateApiQrAndCardsScanQrFromRgb8({
    required List<int> rgbBytes,
    required int width,
    required int height,
  });

  Uint8List crateApiCaptureMetadataEditScrubDngMetadataForShare({
    required List<int> dngBytes,
  });

  void crateApiCaptureMetadataEditScrubVideoLocationFileForShare({
    required String inputPath,
    required String outputPath,
  });

  Uint8List crateApiCaptureMetadataEditScrubVideoLocationForShare({
    required List<int> videoBytes,
  });

  Uint8List crateApiCaptureMetadataEditScrubVideoMetadataForShare({
    required List<int> videoBytes,
  });

  FrbWindowsCameraFormat crateApiSelectBestWindowsCameraFormat({
    required List<FrbWindowsCameraFormat> options,
  });

  String crateApiSerializeRecipeToJson({required FilmRecipe recipe});

  double crateApiFramingAndLimitsSetActiveEditCropFactor({
    required double cropFactor,
  });

  FilmRecipe crateApiSetActiveEngineRecipe({required FilmRecipe recipe});

  FrbPhotoEditDocument crateApiSsotRecipeEditDocApiSetDocumentModifierStrength({
    required FrbPhotoEditDocument doc,
    required BigInt id,
    required double strength,
    required bool isStockLocked,
  });

  BoundedExposureResult crateApiFramingAndLimitsSolveBoundedAutoExposure({
    required MeteredExposureInput metered,
    required SensorExposureCapabilities sensor,
    required AutoExposureLimits limits,
  });

  double crateApiGradingToolsSolveTwoPointHorizonRoll({
    required double startX,
    required double startY,
    required double endX,
    required double endY,
    required double aspectRatio,
  });

  WebAutoExposureDecision crateApiSsotCameraSolveWebBoundedAutoExposureStep({
    required WebAutoExposureInput input,
  });

  StabilizedExposureReadout
  crateApiFramingAndLimitsStabilizeAutoExposureReadout({
    required AutoExposureReadoutInput input,
  });

  Future<String> crateApiCaptureMetadataEditStageScrubbedVideoFileForShare({
    required String sourcePath,
    required String displayFileName,
  });

  ImuOrientationState crateApiSsotCameraStepImuOrientationFilter({
    required ImuOrientationState prev,
    required ImuSampleInput sample,
  });

  Uint8List crateApiCaptureMetadataEditStripMetadataForShare({
    required List<int> encodedBytes,
  });

  Uint8List crateApiCaptureMetadataEditStripPhotoLocationForShare({
    required List<int> photoBytes,
  });

  SpotHealOffsetSuggestion crateApiGradingToolsSuggestSpotHealSource({
    required List<int> photoBytes,
    required double startX,
    required double startY,
    required double endX,
    required double endY,
    required double radius,
  });

  BigInt crateApiCaptureMetadataEditSweepExpiredStagedShareFiles({
    required BigInt maxAgeSeconds,
  });

  FrbPhotoEditDocument
  crateApiSsotRecipeEditDocApiSwitchDocumentStockPreservingLayers({
    required FrbPhotoEditDocument doc,
    required FilmRecipe newStockRecipe,
  });

  FrbPhotoEditDocument crateApiSsotRecipeEditDocApiToggleDocumentModifier({
    required FrbPhotoEditDocument doc,
    required BigInt id,
    required bool isStockLocked,
  });

  AfTrackingUpdate crateApiViewfinderUpdateAfSubjectTracker({
    required List<int> rgbBytes,
    required int width,
    required int height,
  });

  FrbPhotoEditDocument crateApiSsotRecipeEditDocApiUpsertDocumentModifier({
    required FrbPhotoEditDocument doc,
    required FrbRecipeModifier modifier,
    required bool isStockLocked,
  });
}
