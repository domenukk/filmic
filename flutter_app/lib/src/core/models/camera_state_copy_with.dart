part of 'camera_state.dart';

/// Immutable `copyWith` helper for [FilmicStudioState].
extension FilmicStudioStateCopyWithX on FilmicStudioState {
  FilmicStudioState copyWith({
    EngineStatusInfo? engineInfo,
    List<FilmStockPreset>? filmStockCatalog,
    FilmStockId? activeStockId,
    FilmRecipe? activeRecipe,
    FrbPhotoEditDocument? activeEditDocument,
    bool clearActiveEditDocument = false,
    List<SavedFilterStackEntry>? savedFilterStacks,
    bool? modifiersBypassed,
    AutoSolveResult? lastAutoSolveResult,
    bool clearLastAutoSolveResult = false,
    ToneCurveSamples? toneCurveSamples,
    LiveViewfinderFrame? liveFrame,
    double? liveFrameCropFactor,
    String? liveFrameCameraId,
    bool clearLiveFrameCameraId = false,
    bool clearLiveFrame = false,
    LivePreviewSurface? livePreviewSurface,
    int? previewTextureId,
    bool clearPreviewTextureId = false,
    int? previewTextureWidth,
    int? previewTextureHeight,
    bool clearPreviewTextureDimensions = false,
    PreviewRenderMode? previewRenderMode,
    WorkspaceTab? activeWorkspace,
    FilmLabSection? activeFilmLabSection,
    ManualDialParameter? activeDial,
    CaptureMode? captureMode,
    CaptureMode? preferredSinglePhotoMode,
    FilmPushPullStop? activePushPullStop,
    ViewfinderGridMode? gridMode,
    double? lensFocalMm,
    bool clearLensFocalMm = false,
    ScopeDisplayMode? scopeDisplayMode,
    CameraFeedSourceMode? feedSourceMode,
    SyntheticScenePreset? scenePreset,
    AwbAlgorithm? awbAlgorithm,
    double? shutterSpeedS,
    double? focusDistanceM,
    bool? isAutoFocus,
    bool? isAutoExposure,
    ExposureControlMode? exposureControlMode,
    bool? hasManualEvOverride,
    bool? hasManualWbOverride,
    SelfTimerDuration? selfTimer,
    bool? useBayerRawPipeline,
    bool? splitCompareEnabled,
    double? splitCompareRatio,
    SplitCompareBaseline? splitCompareBaseline,
    CameraCaptureStatus? captureStatus,
    String? lastCaptureFailureMessage,
    bool clearLastCaptureFailureMessage = false,
    List<CapturedFrameRecord>? capturedRoll,
    List<CapturedFrameRecord>? trashedRoll,
    List<DamagedRollEntry>? damagedRollEntries,
    RollRestoreStatus? rollRestore,
    int? selectedCaptureIndex,
    double? simulationTimeSec,
    LiveCameraStatus? liveCameraStatus,
    HardwareCameraCapabilities? hardwareCapabilities,
    OutputResolution? outputResolution,
    bool? maxResolutionCaptureEnabled,
    bool? autoMacroEnabled,
    bool? qrScannerEnabled,
    QrScanDetection? detectedViewfinderQr,
    bool clearDetectedViewfinderQr = false,
    FramingViewMode? framingViewMode,
    PinchZoomMode? pinchZoomMode,
    TabletShutterPlacement? tabletShutterPlacement,
    (double, double)? floatingHudPosition,
    bool clearFloatingHudPosition = false,
    bool? isLandscape,
    CaptureOrientation? captureOrientation,
    int? displayRotationDegrees,
    double? horizonRollDegrees,
    HorizonLevelState? horizonLevel,
    bool? isHorizonLevelSettled,
    bool? showLevelIndicator,
    bool? showMiniHistogram,
    bool? showLiveScopes,
    bool? showManualDials,
    bool? showRangefinderHistogram,
    MonoContrastGlassFilter? monoContrastFilter,
    FilmRollSession? filmRollSession,
    List<PhysicalCamera>? availablePhysicalCameras,
    Map<String, double>? cameraApertureFNumbers,
    double? liveApertureFNumber,
    bool clearLiveApertureFNumber = false,
    FocusExposureHudState? focusExposureHud,
    double? gyroMotionMagnitude,
    RecordingState? recordingState,
    List<VideoRollItem>? capturedVideoClips,
    List<VideoRollItem>? trashedVideoClips,
    String? selectedVideoClipId,
    bool clearSelectedVideoClipId = false,
    String? selectedRollItemId,
    bool clearSelectedRollItemId = false,
    Map<String, String>? activeRenderIdByStackId,
    QuickUndoBannerState? quickUndoBanner,
    bool clearQuickUndoBanner = false,
    String? quickUndoStackLabel,
    bool clearQuickUndoStackLabel = false,
    bool? logRecordingEnabled,
    bool? logFlatViewEnabled,
    bool? canEnableLogRecording,
    String? logSourceLabel,
    List<SavedFilmicRecipeEntry>? savedFilmicRecipes,
    String? lastSavedFilmicPath,
    ExportedPhotoBundle? lastExportedBundle,
    bool clearLastExportedBundle = false,
    CustomLutSummary? customLutSummary,
    bool clearCustomLutSummary = false,
    String? lastExportedDeepLink,
    RawMetadataInfo? inspectedDngMetadata,
    bool clearInspectedDngMetadata = false,
    MultiExposureSession? multiExposureSession,
    bool clearMultiExposureSession = false,
    GpsTaggingMode? gpsTaggingMode,
    GpsCoordinates? lastGpsCoordinates,
    bool clearLastGpsCoordinates = false,
    GpsFixStatus? gpsFixStatus,
    int? shutterReleaseSeq,
    String? inFlightCaptureFrameId,
    DateTime? inFlightCapturedAt,
    LiveViewfinderFrame? inFlightPreviewFrame,
    bool clearInFlightCaptureFrameId = false,
    bool? filmLabGradesSelectedPhoto,
    bool? holdingOriginalCompare,
    EditHistoryState? editHistory,
    AutoExposureGuardrails? autoExposureGuardrails,
    bool? isAutoExposureBounded,
    bool? isAutoExposureShutterBounded,
    bool? isAutoExposureIsoBounded,
    int? displayedAutoIso,
    double? autoExposureShortfallEv,
    double? displayedAutoShutterSpeedS,
    bool clearDisplayedAutoExposure = false,
    double? aeExposureTargetOffsetEv,
    bool clearAeExposureTargetOffsetEv = false,
    bool? isHardwareAdjustingExposure,
    PhotoFrameConfig? photoFrameConfig,
    int? framedPreviewRevision,
    FlashMode? flashMode,
    AfAssistLightMode? afAssistLightMode,
    PhotoFileFormat? photoFileFormat,
    int? photoCompressionQuality,
    bool? saveRawDngToLibrary,
    bool? webAutoDownloadCaptures,
    bool? showRewindRollPromptBanner,
    RollStorageBreakdown? storageBreakdown,
    ProStudioPreferences? proStudioPrefs,
    CopiedDarkroomLook? copiedDarkroomLook,
    bool clearCopiedDarkroomLook = false,
    List<SavedCubeLutEntry>? savedCubeLuts,
    String? activeSavedCubeLutId,
    bool clearActiveSavedCubeLutId = false,
    LiveAudioLevelTelemetry? liveAudioTelemetry,
    RangefinderPatchState? rangefinderPatch,
  }) {
    final syncedSelection = FilmicStudioStateProjectionsX._syncCopySelection(
      prev: this,
      nextCapturedRoll: capturedRoll ?? this.capturedRoll,
      nextCapturedVideos: capturedVideoClips ?? this.capturedVideoClips,
      selectedCaptureIndex: selectedCaptureIndex,
      selectedVideoClipId: selectedVideoClipId,
      clearSelectedVideoClipId: clearSelectedVideoClipId,
      selectedRollItemId: selectedRollItemId,
      clearSelectedRollItemId: clearSelectedRollItemId,
      activeRenderIdByStackId: activeRenderIdByStackId,
      inFlightCaptureFrameId: inFlightCaptureFrameId,
      clearInFlightCaptureFrameId: clearInFlightCaptureFrameId,
    );
    return FilmicStudioState(
      engineInfo: engineInfo ?? this.engineInfo,
      filmStockCatalog: filmStockCatalog ?? this.filmStockCatalog,
      activeStockId: activeStockId ?? this.activeStockId,
      activeRecipe: activeRecipe ?? this.activeRecipe,
      activeEditDocument: clearActiveEditDocument
          ? null
          : (activeEditDocument ?? this.activeEditDocument),
      savedFilterStacks: savedFilterStacks ?? this.savedFilterStacks,
      modifiersBypassed: modifiersBypassed ?? this.modifiersBypassed,
      lastAutoSolveResult: clearLastAutoSolveResult
          ? null
          : (lastAutoSolveResult ?? this.lastAutoSolveResult),
      toneCurveSamples: toneCurveSamples ?? this.toneCurveSamples,
      liveFrame: clearLiveFrame ? null : (liveFrame ?? this.liveFrame),
      liveFrameCropFactor: clearLiveFrame
          ? LayoutConstants.unscaledCropFactor
          : (liveFrameCropFactor ?? this.liveFrameCropFactor),
      liveFrameCameraId: (clearLiveFrame || clearLiveFrameCameraId)
          ? null
          : (liveFrameCameraId ?? this.liveFrameCameraId),
      livePreviewSurface: livePreviewSurface ?? this.livePreviewSurface,
      previewTextureId: clearPreviewTextureId
          ? null
          : (previewTextureId ?? this.previewTextureId),
      previewTextureWidth:
          (clearPreviewTextureId || clearPreviewTextureDimensions)
          ? null
          : (previewTextureWidth ?? this.previewTextureWidth),
      previewTextureHeight:
          (clearPreviewTextureId || clearPreviewTextureDimensions)
          ? null
          : (previewTextureHeight ?? this.previewTextureHeight),
      previewRenderMode: previewRenderMode ?? this.previewRenderMode,
      activeWorkspace: activeWorkspace ?? this.activeWorkspace,
      activeFilmLabSection: activeFilmLabSection ?? this.activeFilmLabSection,
      activeDial: activeDial ?? this.activeDial,
      captureMode: captureMode ?? this.captureMode,
      preferredSinglePhotoMode:
          preferredSinglePhotoMode ?? this.preferredSinglePhotoMode,
      activePushPullStop: activePushPullStop ?? this.activePushPullStop,
      gridMode: gridMode ?? this.gridMode,
      lensFocalMm: clearLensFocalMm ? null : (lensFocalMm ?? this.lensFocalMm),
      scopeDisplayMode: scopeDisplayMode ?? this.scopeDisplayMode,
      feedSourceMode: feedSourceMode ?? this.feedSourceMode,
      scenePreset: scenePreset ?? this.scenePreset,
      awbAlgorithm: awbAlgorithm ?? this.awbAlgorithm,
      shutterSpeedS: shutterSpeedS ?? this.shutterSpeedS,
      focusDistanceM: focusDistanceM ?? this.focusDistanceM,
      isAutoFocus: isAutoFocus ?? this.isAutoFocus,
      isAutoExposure: isAutoExposure ?? this.isAutoExposure,
      exposureControlMode:
          exposureControlMode ??
          (isAutoExposure == false
              ? ExposureControlMode.manual
              : (isAutoExposure == true &&
                        this.exposureControlMode == ExposureControlMode.manual
                    ? ExposureControlMode.auto
                    : this.exposureControlMode)),
      hasManualEvOverride: hasManualEvOverride ?? this.hasManualEvOverride,
      hasManualWbOverride: hasManualWbOverride ?? this.hasManualWbOverride,
      selfTimer: selfTimer ?? this.selfTimer,
      useBayerRawPipeline: useBayerRawPipeline ?? this.useBayerRawPipeline,
      splitCompareEnabled: splitCompareEnabled ?? this.splitCompareEnabled,
      splitCompareRatio: splitCompareRatio ?? this.splitCompareRatio,
      splitCompareBaseline: splitCompareBaseline ?? this.splitCompareBaseline,
      captureStatus: captureStatus ?? this.captureStatus,
      lastCaptureFailureMessage: clearLastCaptureFailureMessage
          ? null
          : (lastCaptureFailureMessage ?? this.lastCaptureFailureMessage),
      capturedRoll: capturedRoll ?? this.capturedRoll,
      trashedRoll: trashedRoll ?? this.trashedRoll,
      damagedRollEntries: damagedRollEntries ?? this.damagedRollEntries,
      rollRestore: rollRestore ?? this.rollRestore,
      selectedCaptureIndex: syncedSelection.selectedCaptureIndex,
      simulationTimeSec: simulationTimeSec ?? this.simulationTimeSec,
      liveCameraStatus: liveCameraStatus ?? this.liveCameraStatus,
      hardwareCapabilities: hardwareCapabilities ?? this.hardwareCapabilities,
      outputResolution: outputResolution ?? this.outputResolution,
      maxResolutionCaptureEnabled:
          maxResolutionCaptureEnabled ?? this.maxResolutionCaptureEnabled,
      autoMacroEnabled: autoMacroEnabled ?? this.autoMacroEnabled,
      qrScannerEnabled: qrScannerEnabled ?? this.qrScannerEnabled,
      detectedViewfinderQr: clearDetectedViewfinderQr
          ? null
          : (detectedViewfinderQr ?? this.detectedViewfinderQr),
      framingViewMode: framingViewMode ?? this.framingViewMode,
      pinchZoomMode: pinchZoomMode ?? this.pinchZoomMode,
      tabletShutterPlacement:
          tabletShutterPlacement ?? this.tabletShutterPlacement,
      floatingHudPosition: clearFloatingHudPosition
          ? null
          : (floatingHudPosition ?? this.floatingHudPosition),
      webAutoDownloadCaptures:
          webAutoDownloadCaptures ?? this.webAutoDownloadCaptures,
      isLandscape: isLandscape ?? this.isLandscape,
      captureOrientation: captureOrientation ?? this.captureOrientation,
      displayRotationDegrees:
          displayRotationDegrees ?? this.displayRotationDegrees,
      horizonRollDegrees: horizonRollDegrees ?? this.horizonRollDegrees,
      horizonLevel: horizonLevel ?? this.horizonLevel,
      isHorizonLevelSettled:
          isHorizonLevelSettled ?? this.isHorizonLevelSettled,
      showLevelIndicator: showLevelIndicator ?? this.showLevelIndicator,
      showMiniHistogram: showMiniHistogram ?? this.showMiniHistogram,
      showLiveScopes: showLiveScopes ?? this.showLiveScopes,
      showManualDials: showManualDials ?? this.showManualDials,
      showRangefinderHistogram:
          showRangefinderHistogram ?? this.showRangefinderHistogram,
      monoContrastFilter: monoContrastFilter ?? this.monoContrastFilter,
      filmRollSession: filmRollSession ?? this.filmRollSession,
      availablePhysicalCameras:
          availablePhysicalCameras ?? this.availablePhysicalCameras,
      cameraApertureFNumbers:
          cameraApertureFNumbers ?? this.cameraApertureFNumbers,
      liveApertureFNumber: clearLiveApertureFNumber
          ? null
          : (liveApertureFNumber ?? this.liveApertureFNumber),
      focusExposureHud: focusExposureHud ?? this.focusExposureHud,
      gyroMotionMagnitude: gyroMotionMagnitude ?? this.gyroMotionMagnitude,
      recordingState: recordingState ?? this.recordingState,
      capturedVideoClips: capturedVideoClips != null
          ? pruneVideoRollRecordedFrameBmps(
              capturedVideoClips,
              pinnedClipId:
                  syncedSelection.selectedVideoClipId ??
                  syncedSelection.selectedRollItemId,
            )
          : this.capturedVideoClips,
      trashedVideoClips: trashedVideoClips ?? this.trashedVideoClips,
      selectedVideoClipId: syncedSelection.selectedVideoClipId,
      selectedRollItemId: syncedSelection.selectedRollItemId,
      activeRenderIdByStackId: syncedSelection.activeRenderIdByStackId,
      quickUndoBanner: clearQuickUndoBanner
          ? null
          : (quickUndoBanner ?? this.quickUndoBanner),
      quickUndoStackLabel: clearQuickUndoStackLabel
          ? null
          : (quickUndoStackLabel ?? this.quickUndoStackLabel),
      logRecordingEnabled: logRecordingEnabled ?? this.logRecordingEnabled,
      logFlatViewEnabled: logFlatViewEnabled ?? this.logFlatViewEnabled,
      canEnableLogRecording:
          canEnableLogRecording ?? this.canEnableLogRecording,
      logSourceLabel: logSourceLabel ?? this.logSourceLabel,
      savedFilmicRecipes: savedFilmicRecipes ?? this.savedFilmicRecipes,
      lastSavedFilmicPath: lastSavedFilmicPath ?? this.lastSavedFilmicPath,
      lastExportedBundle: clearLastExportedBundle
          ? null
          : (lastExportedBundle ?? this.lastExportedBundle),
      customLutSummary: clearCustomLutSummary
          ? null
          : (customLutSummary ?? this.customLutSummary),
      lastExportedDeepLink: lastExportedDeepLink ?? this.lastExportedDeepLink,
      inspectedDngMetadata: clearInspectedDngMetadata
          ? null
          : (inspectedDngMetadata ?? this.inspectedDngMetadata),
      multiExposureSession: clearMultiExposureSession
          ? const MultiExposureSession()
          : (multiExposureSession ?? this.multiExposureSession),
      gpsTaggingMode: gpsTaggingMode ?? this.gpsTaggingMode,
      lastGpsCoordinates: clearLastGpsCoordinates
          ? null
          : (lastGpsCoordinates ?? this.lastGpsCoordinates),
      gpsFixStatus: gpsFixStatus ?? this.gpsFixStatus,
      shutterReleaseSeq: shutterReleaseSeq ?? this.shutterReleaseSeq,
      inFlightCaptureFrameId: clearInFlightCaptureFrameId
          ? null
          : (inFlightCaptureFrameId ?? this.inFlightCaptureFrameId),
      inFlightCapturedAt: clearInFlightCaptureFrameId
          ? null
          : (inFlightCapturedAt ?? this.inFlightCapturedAt),
      inFlightPreviewFrame: clearInFlightCaptureFrameId
          ? null
          : (inFlightPreviewFrame ?? this.inFlightPreviewFrame),
      filmLabGradesSelectedPhoto:
          filmLabGradesSelectedPhoto ?? this.filmLabGradesSelectedPhoto,
      holdingOriginalCompare:
          holdingOriginalCompare ?? this.holdingOriginalCompare,
      editHistory: editHistory ?? this.editHistory,
      autoExposureGuardrails:
          autoExposureGuardrails ?? this.autoExposureGuardrails,
      isAutoExposureBounded:
          isAutoExposureBounded ?? this.isAutoExposureBounded,
      isAutoExposureShutterBounded:
          isAutoExposureShutterBounded ?? this.isAutoExposureShutterBounded,
      isAutoExposureIsoBounded:
          isAutoExposureIsoBounded ?? this.isAutoExposureIsoBounded,
      displayedAutoIso: clearDisplayedAutoExposure
          ? null
          : (displayedAutoIso ?? this.displayedAutoIso),
      autoExposureShortfallEv: clearDisplayedAutoExposure
          ? 0.0
          : (autoExposureShortfallEv ?? this.autoExposureShortfallEv),
      displayedAutoShutterSpeedS: clearDisplayedAutoExposure
          ? null
          : (displayedAutoShutterSpeedS ?? this.displayedAutoShutterSpeedS),
      aeExposureTargetOffsetEv:
          (clearDisplayedAutoExposure || clearAeExposureTargetOffsetEv)
          ? null
          : (aeExposureTargetOffsetEv ?? this.aeExposureTargetOffsetEv),
      isHardwareAdjustingExposure:
          (clearDisplayedAutoExposure ||
              (clearAeExposureTargetOffsetEv &&
                  isHardwareAdjustingExposure == null))
          ? false
          : (isHardwareAdjustingExposure ?? this.isHardwareAdjustingExposure),
      photoFrameConfig: photoFrameConfig ?? this.photoFrameConfig,
      framedPreviewRevision:
          framedPreviewRevision ?? this.framedPreviewRevision,
      flashMode: flashMode ?? this.flashMode,
      afAssistLightMode: afAssistLightMode ?? this.afAssistLightMode,
      photoFileFormat: photoFileFormat ?? this.photoFileFormat,
      photoCompressionQuality:
          photoCompressionQuality ?? this.photoCompressionQuality,
      saveRawDngToLibrary: saveRawDngToLibrary ?? this.saveRawDngToLibrary,
      showRewindRollPromptBanner:
          showRewindRollPromptBanner ?? this.showRewindRollPromptBanner,
      storageBreakdown: storageBreakdown ?? this.storageBreakdown,
      proStudioPrefs: proStudioPrefs ?? this.proStudioPrefs,
      copiedDarkroomLook: clearCopiedDarkroomLook
          ? null
          : (copiedDarkroomLook ?? this.copiedDarkroomLook),
      savedCubeLuts: savedCubeLuts ?? this.savedCubeLuts,
      activeSavedCubeLutId: clearActiveSavedCubeLutId
          ? null
          : (activeSavedCubeLutId ?? this.activeSavedCubeLutId),
      liveAudioTelemetry: liveAudioTelemetry ?? this.liveAudioTelemetry,
      rangefinderPatch: rangefinderPatch ?? this.rangefinderPatch,
    );
  }
}
