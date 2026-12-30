part of 'filmic_controller.dart';

/// Session initialization, resource disposal, default recipe seeding,
/// and initial state assembly for [FilmicStudioController].
extension FilmicStudioControllerSessionLifecycleX on FilmicStudioController {
  void _resetSessionFields(Object session) {
    _session = session;
    EngineFrameStreamPump.pausedOffscreen = false;
    _captureCounter = 1;
    _rollRestoreGate = null;
    _preRestoreFrameOffset = 0;
    _unshiftedPreRestoreNumbers.clear();
    _unshiftedPreRestoreRecords.clear();
    _shiftedRecordIds.clear();
    _loadedPreviewLruIds.clear();
    _inFlightPreviewLoads.clear();
    _scopesHydratedFrameIds.clear();
    _inFlightScopesHydrations.clear();
    _inFlightCaptureFlushes.clear();
    _metadataWriteChainByFrameId.clear();
    _qrScanInFlight = false;
    _lastQrScanAt = null;
    _lastQrDetectedAt = null;
    _dismissedQrPayload = null;
    _dismissedQrUntil = null;
    debugQrUrlLauncherOverride = null;
    _fileBackedCapturePaths.clear();
    _activeVideoDevelopClipIds.clear();
    _inFlightResumePendingVideos = null;
    _inFlightReconcileCompletedVideos = null;
    _inFlightVideoLibraryAutoSavesByClipId.clear();
    _loggedLiveFrameSkipInFlight = false;
    _clearQueuedVideoDevelopJobs();
    _isSyncingBackgroundPauseState = false;
    _captureQueue.addIdleListener(_onCaptureQueueIdle);
    _cachedUngradedPreviewId = null;
    _cachedUngradedPreviewBytes = null;
    _clearDeferredEditDocResyncTracking();
    _stashedBypassedLutByController[this] = null;
    _closeActiveDngPreviewSession();
    _cachedRawNegativeId = null;
    _cachedRawNegativeBytes = null;
    _clearFramedPreviewCache();
    _lastBackgroundedAt = null;
    _userModifiedCameraLookBeforeRestore = false;
    _userModifiedLevelBeforeRestore = false;
    _horizonSettleTimer?.cancel();
    _horizonSettleTimer = null;
    _lastHorizonDetentAt = null;
    _lastAccelSample = null;
    _lastAccelSampleAt = null;
    _imuOrientationState =
        FilmicStudioController._uninitializedImuOrientationState;
    _lastGravityReading = null;
    _isSessionLensSettled = false;
    _peakingSensitivityBeforeLoupe = null;
    _mfLoupeAutoHideTimer?.cancel();
    _mfLoupeAutoHideTimer = null;
    _isPinchGestureActive = false;
    _isRoutingLens = false;
    _pendingLensTarget = null;
    _pendingLensIsManualSelection = true;
    final prevLensDrain = _lensRoutingDrainCompleter;
    _lensRoutingDrainCompleter = null;
    if (prevLensDrain != null && !prevLensDrain.isCompleted) {
      prevLensDrain.complete();
    }
    _hardwareActivePhysicalCameraId = null;
    _debugRunSelfTimerInTests = false;
    _selfTimerEpoch += 1;
    _isSelfTimerCountdownActive = false;
    _selfTimerTickTimer?.cancel();
    _selfTimerTickTimer = null;
    final prevSelfTimerCompleter = _selfTimerTickCompleter;
    _selfTimerTickCompleter = null;
    if (prevSelfTimerCompleter != null && !prevSelfTimerCompleter.isCompleted) {
      prevSelfTimerCompleter.complete();
    }
    _isStoppingVideoForBackground = false;
    _lensRouteCallEpoch = 0;
    _hasUserSelectedLens = false;
    _hasUserConfiguredGpsTagging = false;
    _hasPromptedStartupGps = false;
    _gpsPermissionRequestEpoch = 0;
    _inFlightGpsPermissionEpoch = null;
    _oneShotGpsRequestEpoch = 0;
    _cancelActiveOneShotGpsWait?.call();
    _cancelActiveOneShotGpsWait = null;
    _isAppBackgrounded = false;
    _hasExplicitLogRecordingPreference = false;
    _hasDirtyStudioSettings = false;
    _hasDirtyCameraSession = false;
    _cameraSessionPersistDebounceTimer?.cancel();
    _cameraSessionPersistDebounceTimer = null;
    _cameraCustomLutBeforePhotoEdit = null;
    _itemCustomLutBeforeEdit = null;
    _lutRestoreEpoch = 0;
    _clearEngineCustomLut(context: 'resetSessionFields');
    _cancelStagedShareCleanupTimers();
    FilmicHapticService.instance.setEnabled(
      ProStudioPreferences.defaultHapticsEnabled,
    );
    _registerWebStorageQuotaExceededHandler(session);
    _isApplyingRestoredSettings = false;
    _meteringBaseRecipe = null;
    _meteringDerivedRecipe = null;
    _lastDisplayAutoIsoChangedAt = null;
    _lastDisplayAutoShutterChangedAt = null;
    _recipeBeforePushPull = null;
    _activeFilmSimBaselineRecipe = null;
    _photoEditFilmSimBaselineRecipe = null;
    _cameraPushPullBeforePhotoEdit = null;
    _cameraRecipeBeforePushPullStashed = null;
    _cameraFilmSimBaselineBeforePhotoEdit = null;
    _cameraEditDocumentBeforePhotoEdit = null;
    _cameraModifiersBypassedBeforePhotoEdit = false;
    _cameraHasManualEvOverrideBeforePhotoEdit = false;
    _cameraHasManualWbOverrideBeforePhotoEdit = false;
    _deferredNativeZoomTimer?.cancel();
    _deferredNativeZoomTimer = null;
    _lastSentNativeZoomFactor = LayoutConstants.unscaledCropFactor;
    _focusTapEpoch = 0;
    _afTapContinuousTransitionTimer?.cancel();
    _afTapContinuousTransitionTimer = null;
    _afLockedAt = null;
    _afLockedGravity = null;
    _afLockedDistanceM = null;
    _afLockedPeakSharpness = null;
    _isSubjectTrackerLatched = false;
    _userPinnedNonDefaultLens = false;
    _userPinnedCustomZoom = false;
    _macroHandoffReturnFocalMm = null;
    _macroHandoffReturnCameraId = null;
    _macroHandoffExitDistanceM = null;
    _resetMacroHandoffGuards();
    _sessionDefaultMainCameraId = null;
    _accumulatedGyroPanAngleDeg = 0.0;
    _lastGyroSampleAt = null;
    _pendingLiveFrameSceneChanged = false;
    _pendingLiveFrameSceneChangeTapEpoch =
        FilmicStudioController._invalidFocusTapEpoch;
    _lastViewfinderViewportSize = LayoutConstants.defaultViewfinderViewportSize;
    _tapTargetsDetectedFace = false;
    _bridge.resetAfSubjectTracker();
    _activeCameraSwitchFuture = null;
    _activeHardwareGrabCompleter = null;
    _sessionPhotosLibraryUris.clear();
    _reservedRollExposures.clear();
    _cancelledOrTrashedFrameIds.clear();
    _redevelopingPersistedFrameIds.clear();
    _activePendingPhotoJobIds.clear();
    _pendingPhotoJobIdByFrameId.clear();
    _pendingPhotoJobSequence = 0;
    _resetQuickUndoHistory();
  }

  void _registerWebStorageQuotaExceededHandler(Object session) {
    final previous = _webStorageQuotaExceededCallback;
    if (previous != null) {
      clearWebStorageQuotaExceededHandlerIfMatches(previous);
      _webStorageQuotaExceededCallback = null;
    }
    void onQuotaExceeded(String rawMessage) {
      if (!identical(_session, session)) {
        return;
      }
      debugPrint(
        'FilmicStudioController: web storage quota exceeded: $rawMessage',
      );
      final current = _currentStateOrNull;
      if (current == null) {
        return;
      }
      _setState(
        current.copyWith(
          captureStatus: CaptureStatusFailed(
            errorMessage: FilmicErrorSanitizer.sanitize(rawMessage),
          ),
        ),
      );
    }

    _webStorageQuotaExceededCallback = onQuotaExceeded;
    setWebStorageQuotaExceededHandler(onQuotaExceeded);
  }

  void _disposeSession(Object session) {
    if (!identical(_session, session)) {
      return;
    }
    flushPersistedStudioSettings();
    unawaited(flushPersistedCameraSession());
    _session = null;
    _lastCommittedState = null;
    _activeVideoDevelopClipIds.clear();
    _inFlightResumePendingVideos = null;
    _inFlightReconcileCompletedVideos = null;
    _inFlightVideoLibraryAutoSavesByClipId.clear();
    _loggedLiveFrameSkipInFlight = false;
    _clearQueuedVideoDevelopJobs();
    _captureQueue.removeIdleListener(_onCaptureQueueIdle);
    _isShutterAnimating = false;
    _disposeControllerResources();
  }

  void _disposeControllerResources() {
    EngineFrameStreamPump.pausedOffscreen = false;
    _resetQuickUndoHistory();
    _reservedRollExposures.clear();
    _cancelledOrTrashedFrameIds.clear();
    _redevelopingPersistedFrameIds.clear();
    _activePendingPhotoJobIds.clear();
    _pendingPhotoJobIdByFrameId.clear();
    _fileBackedCapturePaths.clear();
    _inFlightCaptureFlushes.clear();
    _metadataWriteChainByFrameId.clear();
    _qrScanInFlight = false;
    _lastQrScanAt = null;
    _lastQrDetectedAt = null;
    _dismissedQrPayload = null;
    _dismissedQrUntil = null;
    debugQrUrlLauncherOverride = null;
    _inFlightGpsPermissionEpoch = null;
    _oneShotGpsRequestEpoch += 1;
    _cancelActiveOneShotGpsWait?.call();
    _cancelActiveOneShotGpsWait = null;
    _inFlightPreviewLoads.clear();
    _loadedPreviewLruIds.clear();
    _scopesHydratedFrameIds.clear();
    _inFlightScopesHydrations.clear();
    _clearDeferredEditDocResyncTracking();
    _stashedBypassedLutByController[this] = null;
    _closeActiveDngPreviewSession();
    _clearVideoEditBaselineCache();
    _clearFramedPreviewCache();
    _cancelStagedShareCleanupTimers();
    MediaMetadataScrubber.sweepExpiredStagedShareFiles();
    _videoRecordingTracker[this]?.cancelTimer();
    _videoRecordingTracker[this] = null;
    _isStoppingVideoForBackground = false;
    _selfTimerEpoch += 1;
    _isSelfTimerCountdownActive = false;
    _selfTimerTickTimer?.cancel();
    _selfTimerTickTimer = null;
    final selfTimerCompleter = _selfTimerTickCompleter;
    _selfTimerTickCompleter = null;
    if (selfTimerCompleter != null && !selfTimerCompleter.isCompleted) {
      selfTimerCompleter.complete();
    }
    _activeCameraSwitchFuture = null;
    _isRoutingLens = false;
    _pendingLensTarget = null;
    final lensDrain = _lensRoutingDrainCompleter;
    _lensRoutingDrainCompleter = null;
    if (lensDrain != null && !lensDrain.isCompleted) {
      lensDrain.complete();
    }
    _hardwareActivePhysicalCameraId = null;
    final grabCompleter = _activeHardwareGrabCompleter;
    _activeHardwareGrabCompleter = null;
    if (grabCompleter != null && !grabCompleter.isCompleted) {
      grabCompleter.complete();
    }
    _mfLoupeAutoHideTimer?.cancel();
    _mfLoupeAutoHideTimer = null;
    _afTapContinuousTransitionTimer?.cancel();
    _afTapContinuousTransitionTimer = null;
    _deferredNativeZoomTimer?.cancel();
    _deferredNativeZoomTimer = null;
    _settingsPersistDebounceTimer?.cancel();
    _settingsPersistDebounceTimer = null;
    _cameraSessionPersistDebounceTimer?.cancel();
    _cameraSessionPersistDebounceTimer = null;
    _hasDirtyCameraSession = false;
    final quotaCallback = _webStorageQuotaExceededCallback;
    _webStorageQuotaExceededCallback = null;
    if (quotaCallback != null) {
      clearWebStorageQuotaExceededHandlerIfMatches(quotaCallback);
    }
    _fullResRedevelopDebounceTimer?.cancel();
    _fullResRedevelopDebounceTimer = null;
    _deepLinkDebounceTimer?.cancel();
    _deepLinkDebounceTimer = null;
    _disarmErrorStatusTimer();
    _cancelHorizonTrackingTimers();
    _stopPreviewSubscription();
    final gravitySub = _gravitySubscription;
    _gravitySubscription = null;
    if (gravitySub != null) {
      unawaited(gravitySub.cancel());
    }
    _cameraService.disableLiveCamera();
    final gpsSub = _gpsLocationSubscription;
    _gpsLocationSubscription = null;
    if (gpsSub != null) {
      unawaited(gpsSub.cancel());
    }
    final shutterSub = _hardwareShutterSubscription;
    _hardwareShutterSubscription = null;
    if (shutterSub != null) {
      unawaited(shutterSub.cancel());
    }
  }

  ({List<SavedFilmicRecipeEntry> savedFilmicRecipes, String? initialSavedPath})
  _seedDefaultRecipesIfEmpty(FilmRecipe sanitizedRecipe) {
    var savedFilmicRecipes = _recipeIo.listSavedFilmicRecipes(_bridge.fromJson);
    String? initialSavedPath;
    if (savedFilmicRecipes.isEmpty) {
      try {
        initialSavedPath = _recipeIo.saveRecipeToFilmicFile(
          recipe: sanitizedRecipe,
          serializedFilmicJson: _bridge.toJson(sanitizedRecipe),
        );
        final cinePreset = _bridge.presetForStock(FilmStockId.tungsten800T);
        _recipeIo.saveRecipeToFilmicFile(
          recipe: cinePreset.recipe,
          serializedFilmicJson: _bridge.toJson(cinePreset.recipe),
        );
        savedFilmicRecipes = _recipeIo.listSavedFilmicRecipes(_bridge.fromJson);
      } on Object catch (err) {
        debugPrint(
          'FilmicStudioController: initial .filmic seed skipped (sandbox/read-only): $err',
        );
      }
    } else {
      initialSavedPath = savedFilmicRecipes.first.filePath;
    }
    return (
      savedFilmicRecipes: savedFilmicRecipes,
      initialSavedPath: initialSavedPath,
    );
  }

  Future<void> _hydrateDefaultRecipesOnBoot(
    Object session,
    FilmRecipe sanitizedRecipe,
  ) async {
    try {
      var savedFilmicRecipes = await _recipeIo.listSavedFilmicRecipesAsync(
        _bridge.fromJson,
      );
      if (!identical(_session, session)) {
        return;
      }
      String? initialSavedPath;
      if (savedFilmicRecipes.isEmpty) {
        try {
          initialSavedPath = await _recipeIo.saveRecipeToFilmicFileAsync(
            recipe: sanitizedRecipe,
            serializedFilmicJson: _bridge.toJson(sanitizedRecipe),
          );
          final cinePreset = _bridge.presetForStock(FilmStockId.tungsten800T);
          await _recipeIo.saveRecipeToFilmicFileAsync(
            recipe: cinePreset.recipe,
            serializedFilmicJson: _bridge.toJson(cinePreset.recipe),
          );
          savedFilmicRecipes = await _recipeIo.listSavedFilmicRecipesAsync(
            _bridge.fromJson,
          );
        } on Object catch (err) {
          debugPrint(
            'FilmicStudioController: async initial .filmic seed skipped (sandbox/read-only): $err',
          );
        }
      } else {
        initialSavedPath = savedFilmicRecipes.first.filePath;
      }
      if (!identical(_session, session)) {
        return;
      }
      final current = _currentStateOrNull;
      if (current != null && current.savedFilmicRecipes.isEmpty) {
        _setState(
          current.copyWith(
            savedFilmicRecipes: savedFilmicRecipes,
            lastSavedFilmicPath: initialSavedPath,
          ),
        );
      }
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: async boot .filmic recipe hydration skipped: $err',
      );
    }
  }

  FilmicStudioState _createInitialState({
    required EngineStatusInfo engineInfo,
    required List<FilmStockPreset> catalog,
    required FilmStockId initialStockId,
    required FilmRecipe sanitizedRecipe,
    required ToneCurveSamples toneCurves,
    required List<SavedFilmicRecipeEntry> savedFilmicRecipes,
    required String? initialSavedPath,
  }) {
    final defaultGpsMode = _bridge.defaultGpsTaggingMode();
    final baseInitialState = FilmicStudioState(
      engineInfo: engineInfo,
      filmStockCatalog: catalog,
      activeStockId: initialStockId,
      activeRecipe: sanitizedRecipe,
      toneCurveSamples: toneCurves,
      editHistory: EditHistoryState.seeded(
        recipe: sanitizedRecipe,
        stockId: initialStockId,
        stockName: _stockNameForId(initialStockId, catalog),
      ),
      activeWorkspace: WorkspaceTab.viewfinder,
      activeFilmLabSection: FilmLabSection.filmStocks,
      activeDial: ManualDialParameter.exposureComp,
      captureMode: CaptureMode.photo,
      gridMode: ViewfinderGridMode.ruleOfThirds,
      scopeDisplayMode: ScopeDisplayMode.dualScopes,
      feedSourceMode: CameraFeedSourceMode.webOrDeviceCamera,
      liveCameraStatus: const LiveCameraConnecting(),
      scenePreset: SyntheticScenePreset.colorCheckerStudio,
      awbAlgorithm: AwbAlgorithm.weightedGrayWorld,
      shutterSpeedS: AppConstants.defaultShutterSpeedS,
      focusDistanceM: AppConstants.defaultFocusDistanceM,
      isAutoFocus: true,
      useBayerRawPipeline: true,
      showLevelIndicator: true,
      splitCompareEnabled: false,
      splitCompareRatio: AppConstants.defaultSplitCompareRatio,
      captureStatus: const CaptureStatusIdle(),
      capturedRoll: const <CapturedFrameRecord>[],
      damagedRollEntries: const <DamagedRollEntry>[],
      rollRestore: const RollRestoring(),
      filmRollSession: const FilmRollSession.unloaded(),
      selectedCaptureIndex: 0,
      simulationTimeSec: 0.0,
      savedFilmicRecipes: savedFilmicRecipes,
      lastSavedFilmicPath: initialSavedPath,
      lastExportedDeepLink: _bridge.encodeDeepLink(sanitizedRecipe),
      gpsTaggingMode: defaultGpsMode,
      gpsFixStatus: defaultGpsMode == GpsTaggingMode.off
          ? GpsFixStatus.off
          : GpsFixStatus.acquiring,
    );
    return baseInitialState.copyWith(
      focusExposureHud: baseInitialState.focusExposureHud.copyWith(
        exposureBiasEv: sanitizedRecipe.exposureCompensation.clamp(
          minHudExposureBiasEv,
          maxHudExposureBiasEv,
        ),
        dofZone: baseInitialState.computeActiveSensorDofZone(_bridge),
      ),
    );
  }

  void _resetMacroHandoffGuards() {
    _macroHandoffSwitchedAt = null;
    _macroHandoffConditionSince = null;
    _macroHandoffBounceCount = 0;
  }
}
