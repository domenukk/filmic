part of 'filmic_controller.dart';

const Duration _studioSettingsPersistDebounceDuration =
    Duration(milliseconds: 220);

/// Automatic persistence and startup restoration of photographer camera, Film Lab,
/// monitoring, and Settings preferences (`studio_settings.json`).
extension FilmicStudioControllerSettingsPersistenceX on FilmicStudioController {
  FilmStockId _effectivePersistedStockId(FilmicStudioState s) =>
      s.filmLabGradesSelectedPhoto
          ? (_cameraStockBeforePhotoEdit ?? s.activeStockId)
          : s.activeStockId;

  FilmPushPullStop _effectivePersistedPushPullStop(FilmicStudioState s) =>
      s.filmLabGradesSelectedPhoto
          ? (_cameraPushPullBeforePhotoEdit ?? s.activePushPullStop)
          : s.activePushPullStop;

  String? _effectivePersistedSavedCubeLutId(FilmicStudioState s) =>
      s.filmLabGradesSelectedPhoto
          ? _cameraCustomLutBeforePhotoEdit?.activeSavedCubeLutId
          : s.activeSavedCubeLutId;

  double _effectivePersistedLutMixStrength(FilmicStudioState s) =>
      s.filmLabGradesSelectedPhoto
          ? (_cameraCustomLutBeforePhotoEdit?.mixStrength ??
              s.proStudioPrefs.customLutMixStrength)
          : s.proStudioPrefs.customLutMixStrength;

  FilmRecipe _rawPersistedBaseRecipe(FilmicStudioState s) =>
      s.filmLabGradesSelectedPhoto
          ? (_cameraRecipeBeforePhotoEdit ?? s.activeRecipe)
          : s.activeRecipe;

  FilmRecipe _effectivePersistedRecipe(FilmicStudioState s) {
    final base = _rawPersistedBaseRecipe(s);
    final preLoupePeaking = _peakingSensitivityBeforeLoupe;
    if (preLoupePeaking != null &&
        (base.peakingSensitivity - preLoupePeaking).abs() >
            LayoutConstants.microFloatComparisonEpsilon) {
      return base.copyWith(peakingSensitivity: preLoupePeaking);
    }
    return base;
  }

  double? _effectivePersistedLensFocalMm(FilmicStudioState s) {
    if (!_hasUserSelectedLens) {
      return null;
    }
    if (s.hardwareCapabilities.lensFacing == CameraLensFacing.front) {
      return _savedRearCameraLensFocalMm;
    }
    return s.lensFocalMm;
  }

  /// Whether [next] is [previous] with only the latest live AE metering folded
  /// in (`_syncSensorExposureAndFocus`): a per-frame camera reading, not a
  /// photographer setting, so it must not reset the save debounce (which would
  /// never fire while the camera streams) or mark settings dirty (which would
  /// make a slower roll restore discard the saved settings).
  bool _isMeteringOnlyRecipeSwap(FilmRecipe previous, FilmRecipe next) =>
      identical(previous, _meteringBaseRecipe) &&
      identical(next, _meteringDerivedRecipe);

  /// Fast $O(1)$ zero-allocation check so 30fps live camera preview updates
  /// (`liveFrame`, `gyroMotionMagnitude`, `horizonRollDegrees`, `rangefinderPatch`)
  /// return immediately without allocating or serializing JSON.
  bool _hasPersistedStudioSettingsChanged(
    FilmicStudioState prev,
    FilmicStudioState next,
  ) {
    final prevBase = _rawPersistedBaseRecipe(prev);
    final nextBase = _rawPersistedBaseRecipe(next);
    if (!identical(prevBase, nextBase) &&
        !_isMeteringOnlyRecipeSwap(prevBase, nextBase) &&
        _effectivePersistedRecipe(prev) != _effectivePersistedRecipe(next)) {
      return true;
    }
    return _effectivePersistedStockId(prev) !=
            _effectivePersistedStockId(next) ||
        _effectivePersistedPushPullStop(prev) !=
            _effectivePersistedPushPullStop(next) ||
        prev.focusExposureHud.exposureBiasEv !=
            next.focusExposureHud.exposureBiasEv ||
        prev.captureMode != next.captureMode ||
        prev.preferredSinglePhotoMode != next.preferredSinglePhotoMode ||
        _effectivePersistedLensFocalMm(prev) !=
            _effectivePersistedLensFocalMm(next) ||
        prev.gridMode != next.gridMode ||
        prev.framingViewMode != next.framingViewMode ||
        prev.pinchZoomMode != next.pinchZoomMode ||
        prev.outputResolution != next.outputResolution ||
        prev.maxResolutionCaptureEnabled != next.maxResolutionCaptureEnabled ||
        prev.autoMacroEnabled != next.autoMacroEnabled ||
        prev.qrScannerEnabled != next.qrScannerEnabled ||
        prev.useBayerRawPipeline != next.useBayerRawPipeline ||
        prev.tabletShutterPlacement != next.tabletShutterPlacement ||
        prev.focusExposureHud.afTrackingMode !=
            next.focusExposureHud.afTrackingMode ||
        (_hasUserConfiguredGpsTagging &&
            prev.gpsTaggingMode != next.gpsTaggingMode) ||
        (_hasExplicitLogRecordingPreference &&
            prev.logRecordingEnabled != next.logRecordingEnabled) ||
        prev.showLevelIndicator != next.showLevelIndicator ||
        prev.showMiniHistogram != next.showMiniHistogram ||
        prev.showLiveScopes != next.showLiveScopes ||
        prev.showRangefinderHistogram != next.showRangefinderHistogram ||
        prev.scopeDisplayMode != next.scopeDisplayMode ||
        prev.awbAlgorithm != next.awbAlgorithm ||
        prev.monoContrastFilter != next.monoContrastFilter ||
        prev.selfTimer != next.selfTimer ||
        prev.splitCompareEnabled != next.splitCompareEnabled ||
        prev.splitCompareRatio != next.splitCompareRatio ||
        prev.flashMode != next.flashMode ||
        prev.afAssistLightMode != next.afAssistLightMode ||
        prev.photoFileFormat != next.photoFileFormat ||
        prev.photoCompressionQuality != next.photoCompressionQuality ||
        prev.saveRawDngToLibrary != next.saveRawDngToLibrary ||
        prev.webAutoDownloadCaptures != next.webAutoDownloadCaptures ||
        _effectivePersistedSavedCubeLutId(prev) !=
            _effectivePersistedSavedCubeLutId(next) ||
        _effectivePersistedLutMixStrength(prev) !=
            _effectivePersistedLutMixStrength(next) ||
        prev.proStudioPrefs.copyWith(
              customLutMixStrength:
                  ProStudioPreferences.defaultCustomLutMixStrength,
            ) !=
            next.proStudioPrefs.copyWith(
              customLutMixStrength:
                  ProStudioPreferences.defaultCustomLutMixStrength,
            ) ||
        prev.floatingHudPosition != next.floatingHudPosition;
  }

  PersistedStudioSettings _snapshotPersistedStudioSettings(
    FilmicStudioState s,
  ) =>
      PersistedStudioSettings(
        activeStockId: _effectivePersistedStockId(s),
        activePushPullStop: _effectivePersistedPushPullStop(s),
        activeRecipe: _effectivePersistedRecipe(s),
        exposureBiasEv: s.focusExposureHud.exposureBiasEv,
        captureMode: s.captureMode,
        preferredSinglePhotoMode: s.preferredSinglePhotoMode,
        lensFocalMm: _effectivePersistedLensFocalMm(s),
        gridMode: s.gridMode,
        framingViewMode: s.framingViewMode,
        pinchZoomMode: PinchZoomMode.continuous,
        outputResolution: s.outputResolution,
        maxResolutionCaptureEnabled: s.maxResolutionCaptureEnabled,
        autoMacroEnabled: s.autoMacroEnabled,
        qrScannerEnabled: s.qrScannerEnabled,
        useBayerRawPipeline: s.useBayerRawPipeline,
        tabletShutterPlacement: s.tabletShutterPlacement,
        afTrackingMode: s.focusExposureHud.afTrackingMode,
        gpsTaggingMode: _hasUserConfiguredGpsTagging ? s.gpsTaggingMode : null,
        logRecordingEnabled:
            _hasExplicitLogRecordingPreference ? s.logRecordingEnabled : null,
        showLevelIndicator: s.showLevelIndicator,
        showMiniHistogram: s.showMiniHistogram,
        showLiveScopes: s.showLiveScopes,
        showRangefinderHistogram: s.showRangefinderHistogram,
        scopeDisplayMode: s.scopeDisplayMode,
        awbAlgorithm: s.awbAlgorithm,
        monoContrastFilter: s.monoContrastFilter,
        selfTimer: s.selfTimer,
        splitCompareEnabled: s.splitCompareEnabled,
        splitCompareRatio: s.splitCompareRatio,
        flashMode: s.flashMode,
        afAssistLightMode: s.afAssistLightMode,
        photoFileFormat: s.photoFileFormat,
        photoCompressionQuality: s.photoCompressionQuality,
        saveRawDngToLibrary: s.saveRawDngToLibrary,
        webAutoDownloadCaptures: s.webAutoDownloadCaptures,
        shareMetadataPolicy: s.proStudioPrefs.shareMetadataPolicy,
        hapticsEnabled: s.proStudioPrefs.hapticsEnabled,
        proVideoFrameRate: s.proStudioPrefs.proVideoFrameRate,
        proVideoShutterAngle: s.proStudioPrefs.proVideoShutterAngle,
        videoStabilizationMode: s.proStudioPrefs.videoStabilizationMode,
        proAudioInputMode: s.proStudioPrefs.proAudioInputMode,
        customLutMixStrength: _effectivePersistedLutMixStrength(s),
        activeSavedCubeLutId: _effectivePersistedSavedCubeLutId(s),
        floatingHudPosition: s.floatingHudPosition,
      );

  void _syncPersistedStudioSettings(
    FilmicStudioState? previous,
    FilmicStudioState next,
  ) {
    if (_isApplyingRestoredSettings || previous == null) {
      return;
    }
    if (!_hasPersistedStudioSettingsChanged(previous, next)) {
      return;
    }
    _markStudioSettingsDirtyAndPersist(next);
  }

  void _markStudioSettingsDirtyAndPersist(FilmicStudioState current) {
    if (_isApplyingRestoredSettings) {
      return;
    }
    _hasDirtyStudioSettings = true;
    if (current.rollRestore is RollRestoring) {
      return;
    }
    if (_captureWorker.runsSynchronouslyInTests) {
      flushPersistedStudioSettings();
      return;
    }
    _settingsPersistDebounceTimer?.cancel();
    _settingsPersistDebounceTimer = Timer(
      _studioSettingsPersistDebounceDuration,
      flushPersistedStudioSettings,
    );
  }

  /// Immediately writes any pending studio settings changes to `studio_settings.json`.
  void flushPersistedStudioSettings() {
    _settingsPersistDebounceTimer?.cancel();
    _settingsPersistDebounceTimer = null;
    if (!_hasDirtyStudioSettings || _session == null) {
      return;
    }
    final current = _currentStateOrNull ?? _lastCommittedState;
    if (current == null || current.rollRestore is RollRestoring) {
      return;
    }
    _hasDirtyStudioSettings = false;
    unawaited(
      _rollStore
          .persistStudioSettings(_snapshotPersistedStudioSettings(current)),
    );
  }

  FilmicStudioState _mergeRestoredStudioSettings({
    required FilmicStudioState current,
    required FilmRollSession restoredSession,
    required PersistedStudioSettings? saved,
  }) {
    if (saved?.gpsTaggingMode != null) {
      _hasUserConfiguredGpsTagging = true;
    }
    final baseStockId = restoredSession.isStockLocked
        ? restoredSession.lockedStockId
        : (!_hasDirtyStudioSettings && saved?.activeStockId != null
            ? saved!.activeStockId!
            : current.activeStockId);
    if (saved == null || _hasDirtyStudioSettings) {
      return current.copyWith(
        activeStockId: baseStockId,
        pinchZoomMode: PinchZoomMode.continuous,
      );
    }

    final prepared = _prepareRestoredLookFromSavedSettings(
      current: current,
      restoredSession: restoredSession,
      saved: saved,
      baseStockId: baseStockId,
    );
    final basePresetRecipe = _bridge.presetForStock(baseStockId).recipe;
    _activeFilmSimBaselineRecipe = basePresetRecipe;
    final restoredHaptics =
        saved.hapticsEnabled ?? current.proStudioPrefs.hapticsEnabled;
    FilmicHapticService.instance.setEnabled(restoredHaptics);
    final restoredLutMix = (saved.customLutMixStrength ??
            current.proStudioPrefs.customLutMixStrength)
        .clamp(
      ProStudioPreferences.minCustomLutMixStrength,
      ProStudioPreferences.maxCustomLutMixStrength,
    );
    var restoredSavedLuts = current.savedCubeLuts;
    CustomLutSummary? restoredLutSummary = current.customLutSummary;
    String? restoredLutId = current.activeSavedCubeLutId;
    var restoredHistoryLut = _snapshotActiveCustomLut(fromState: current);
    if (!_userModifiedCameraLookBeforeRestore &&
        saved.activeSavedCubeLutId != null &&
        saved.activeSavedCubeLutId!.isNotEmpty) {
      try {
        restoredSavedLuts = _recipeIo.listSavedCubeLuts();
      } on Object catch (err) {
        debugPrint(
          'FilmicStudioController: cold-boot saved LUT library list skipped: $err',
        );
      }
      final candidate = _resolveSavedCubeLutSnapshot(
        savedCubeLutId: saved.activeSavedCubeLutId,
        customLutMixStrength: restoredLutMix,
        libraryEntries: restoredSavedLuts,
      );
      final appliedSummary = _applyEngineCustomLutSnapshot(
        candidate,
        context: 'restoreStudioSettingsLut',
      );
      restoredLutSummary = appliedSummary;
      restoredLutId =
          appliedSummary != null ? candidate.activeSavedCubeLutId : null;
      restoredHistoryLut = CustomLutSessionSnapshot(
        rawText: appliedSummary != null ? candidate.rawText : null,
        summary: appliedSummary,
        activeSavedCubeLutId: restoredLutId,
        mixStrength: restoredLutMix,
      );
    }
    final merged = current.copyWith(
      activeStockId: baseStockId,
      activePushPullStop: prepared.pushPullStop,
      activeRecipe: prepared.sanitizedRecipe,
      clearActiveEditDocument:
          !identical(prepared.sanitizedRecipe, current.activeRecipe),
      toneCurveSamples: prepared.toneCurves,
      savedCubeLuts: restoredSavedLuts,
      customLutSummary: restoredLutSummary,
      clearCustomLutSummary: restoredLutSummary == null,
      activeSavedCubeLutId: restoredLutId,
      clearActiveSavedCubeLutId: restoredLutId == null,
      hasManualEvOverride: FilmicStudioController._computeHasManualEvOverride(
        prepared.sanitizedRecipe,
        prepared.pushPullStop,
      ),
      hasManualWbOverride: FilmicStudioController._computeHasManualWbOverride(
        prepared.sanitizedRecipe,
        basePresetRecipe,
      ),
      editHistory: EditHistoryState.seeded(
        recipe: prepared.sanitizedRecipe,
        stockId: baseStockId,
        stockName: _stockNameForId(baseStockId, current.filmStockCatalog),
        pushPullStop: prepared.pushPullStop,
        customLut: restoredHistoryLut,
      ),
      lastExportedDeepLink: _bridge.encodeDeepLink(prepared.sanitizedRecipe),
      captureMode: prepared.captureMode,
      preferredSinglePhotoMode: prepared.preferredSinglePhotoMode,
      shutterSpeedS: prepared.shutterSpeedS,
      lensFocalMm: saved.lensFocalMm ?? current.lensFocalMm,
      gridMode: saved.gridMode ?? current.gridMode,
      framingViewMode: saved.framingViewMode ?? current.framingViewMode,
      pinchZoomMode: PinchZoomMode.continuous,
      outputResolution: saved.outputResolution ?? current.outputResolution,
      maxResolutionCaptureEnabled: saved.maxResolutionCaptureEnabled ??
          current.maxResolutionCaptureEnabled,
      autoMacroEnabled: saved.autoMacroEnabled ?? current.autoMacroEnabled,
      qrScannerEnabled: saved.qrScannerEnabled ?? current.qrScannerEnabled,
      useBayerRawPipeline:
          saved.useBayerRawPipeline ?? current.useBayerRawPipeline,
      tabletShutterPlacement:
          saved.tabletShutterPlacement ?? current.tabletShutterPlacement,
      gpsTaggingMode: prepared.gpsMode,
      gpsFixStatus: prepared.gpsMode == GpsTaggingMode.off
          ? GpsFixStatus.off
          : (current.gpsFixStatus == GpsFixStatus.off
              ? GpsFixStatus.acquiring
              : current.gpsFixStatus),
      clearLastGpsCoordinates: prepared.gpsMode == GpsTaggingMode.off,
      logRecordingEnabled: prepared.logEnabled,
      showLevelIndicator:
          saved.showLevelIndicator ?? current.showLevelIndicator,
      showMiniHistogram: saved.showMiniHistogram ?? current.showMiniHistogram,
      showLiveScopes: saved.showLiveScopes ?? current.showLiveScopes,
      showRangefinderHistogram:
          saved.showRangefinderHistogram ?? current.showRangefinderHistogram,
      scopeDisplayMode: saved.scopeDisplayMode ?? current.scopeDisplayMode,
      awbAlgorithm: saved.awbAlgorithm ?? current.awbAlgorithm,
      monoContrastFilter:
          saved.monoContrastFilter ?? current.monoContrastFilter,
      selfTimer: saved.selfTimer ?? current.selfTimer,
      splitCompareEnabled:
          saved.splitCompareEnabled ?? current.splitCompareEnabled,
      splitCompareRatio: saved.splitCompareRatio ?? current.splitCompareRatio,
      flashMode: saved.flashMode ?? current.flashMode,
      afAssistLightMode: saved.afAssistLightMode ?? current.afAssistLightMode,
      photoFileFormat: saved.photoFileFormat ?? current.photoFileFormat,
      photoCompressionQuality:
          saved.photoCompressionQuality ?? current.photoCompressionQuality,
      saveRawDngToLibrary:
          saved.saveRawDngToLibrary ?? current.saveRawDngToLibrary,
      webAutoDownloadCaptures:
          saved.webAutoDownloadCaptures ?? current.webAutoDownloadCaptures,
      proStudioPrefs: current.proStudioPrefs.copyWith(
        shareMetadataPolicy: saved.shareMetadataPolicy,
        hapticsEnabled: restoredHaptics,
        proVideoFrameRate: saved.proVideoFrameRate,
        proVideoShutterAngle: saved.proVideoShutterAngle,
        videoStabilizationMode: saved.videoStabilizationMode,
        proAudioInputMode: saved.proAudioInputMode,
        customLutMixStrength: restoredLutMix,
      ),
      floatingHudPosition:
          saved.floatingHudPosition ?? current.floatingHudPosition,
      focusExposureHud: current.focusExposureHud.copyWith(
        exposureBiasEv: prepared.exposureBiasEv,
        afTrackingMode:
            saved.afTrackingMode ?? current.focusExposureHud.afTrackingMode,
      ),
    );
    return merged.copyWith(
      focusExposureHud: merged.focusExposureHud.copyWith(
        dofZone: merged.computeActiveSensorDofZone(_bridge),
      ),
    );
  }

  ({
    CaptureMode captureMode,
    CaptureMode preferredSinglePhotoMode,
    bool logEnabled,
    FilmPushPullStop pushPullStop,
    FilmRecipe sanitizedRecipe,
    ToneCurveSamples toneCurves,
    double exposureBiasEv,
    GpsTaggingMode gpsMode,
    double shutterSpeedS,
  }) _prepareRestoredLookFromSavedSettings({
    required FilmicStudioState current,
    required FilmRollSession restoredSession,
    required PersistedStudioSettings saved,
    required FilmStockId baseStockId,
  }) {
    final restoredCaptureMode = saved.captureMode ?? current.captureMode;
    final savedPreferred = saved.preferredSinglePhotoMode;
    final restoredPreferredSingle =
        (savedPreferred != null && savedPreferred.isSingleShotPhoto)
            ? savedPreferred
            : (restoredCaptureMode.isSingleShotPhoto
                ? restoredCaptureMode
                : current.preferredSinglePhotoMode);
    final restoredLogEnabled =
        saved.logRecordingEnabled ?? current.logRecordingEnabled;
    if (saved.logRecordingEnabled != null) {
      _hasExplicitLogRecordingPreference = true;
    }
    if (saved.gpsTaggingMode != null) {
      _hasUserConfiguredGpsTagging = true;
      if (saved.gpsTaggingMode == GpsTaggingMode.off) {
        _gpsLocationSubscription?.cancel();
        _gpsLocationSubscription = null;
      }
    }
    if (saved.lensFocalMm != null && !_hasUserSelectedLens) {
      _hasUserSelectedLens = true;
      _isSessionLensSettled = true;
    }
    final targetLogMode =
        (restoredCaptureMode == CaptureMode.video && restoredLogEnabled
                ? SensorLogMode.acesCct
                : SensorLogMode.linearScene)
            .toRust();
    final stockOverriddenByRollLock = restoredSession.isStockLocked &&
        saved.activeStockId != null &&
        saved.activeStockId != baseStockId;
    final useSavedRecipe =
        saved.activeRecipe != null && !stockOverriddenByRollLock;
    final rawRecipe = useSavedRecipe
        ? saved.activeRecipe!
        : (baseStockId != current.activeStockId
            ? _bridge.presetForStock(baseStockId).recipe
            : current.activeRecipe);
    final restoredPushPull = useSavedRecipe
        ? (saved.activePushPullStop ?? FilmPushPullStop.boxSpeed)
        : (baseStockId != current.activeStockId
            ? FilmPushPullStop.boxSpeed
            : current.activePushPullStop);
    final sanitizedRecipe = _bridge.sanitize(
      rawRecipe.copyWith(logMode: targetLogMode),
    );
    _recipeBeforePushPull = restoredPushPull == FilmPushPullStop.boxSpeed
        ? null
        : _bridge.sanitize(
            restoredPushPull.removeFromRecipe(sanitizedRecipe),
          );
    final restoredEv =
        (saved.exposureBiasEv ?? sanitizedRecipe.exposureCompensation)
            .clamp(minHudExposureBiasEv, maxHudExposureBiasEv);
    final restoredShutterS = restoredCaptureMode == CaptureMode.video
        ? 1.0 /
            _bridge.default180DegreeShutterDenominator(
              FilmicStudioControllerVideoX.defaultCinemaFps,
            )
        : current.shutterSpeedS;
    return (
      captureMode: restoredCaptureMode,
      preferredSinglePhotoMode: restoredPreferredSingle,
      logEnabled: restoredLogEnabled,
      pushPullStop: restoredPushPull,
      sanitizedRecipe: sanitizedRecipe,
      toneCurves: _bridge.evaluateToneCurves(sanitizedRecipe),
      exposureBiasEv: restoredEv,
      gpsMode: saved.gpsTaggingMode ?? current.gpsTaggingMode,
      shutterSpeedS: restoredShutterS,
    );
  }

  /// Toggles the compact corner histogram overlay on the viewfinder.
  void toggleMiniHistogram() =>
      setShowMiniHistogram(!_currentState.showMiniHistogram);

  /// Sets whether the compact corner histogram overlay is displayed on the viewfinder.
  void setShowMiniHistogram(bool visible) {
    if (_currentState.showMiniHistogram == visible) {
      return;
    }
    _setState(_currentState.copyWith(showMiniHistogram: visible));
  }

  /// Toggles the live waveform/parade scopes panel on the viewfinder.
  void toggleLiveScopes() => setShowLiveScopes(!_currentState.showLiveScopes);

  /// Sets whether the live waveform/parade scopes panel is displayed on the viewfinder.
  void setShowLiveScopes(bool visible) {
    if (_currentState.showLiveScopes == visible) {
      return;
    }
    _setState(_currentState.copyWith(showLiveScopes: visible));
  }

  /// Toggles the rangefinder top plate between lens engraving and 64-bin Zone histogram.
  void toggleRangefinderHistogram() =>
      setShowRangefinderHistogram(!_currentState.showRangefinderHistogram);

  /// Sets whether the rangefinder top plate shows the 64-bin Zone histogram.
  void setShowRangefinderHistogram(bool visible) {
    if (_currentState.showRangefinderHistogram == visible) {
      return;
    }
    _setState(_currentState.copyWith(showRangefinderHistogram: visible));
  }

  /// Selects the output photo compression format (`JPEG` vs `Lossy WebP`).
  void setPhotoFileFormat(PhotoFileFormat format) {
    if (_currentState.photoFileFormat == format) {
      return;
    }
    _setState(_currentState.copyWith(photoFileFormat: format));
  }

  /// Sets the lossy compression quality (`95` Archival, `88` Balanced, `80` Compact).
  void setPhotoCompressionQuality(int quality) {
    final normalized = PhotoQualityTier.normalizeQuality(quality);
    if (_currentState.photoCompressionQuality == normalized) {
      return;
    }
    _setState(_currentState.copyWith(photoCompressionQuality: normalized));
  }

  /// Dismisses the inline "Rewind & Load New Roll" prompt banner.
  void dismissRewindRollPromptBanner() {
    if (!_currentState.showRewindRollPromptBanner) {
      return;
    }
    _setState(_currentState.copyWith(showRewindRollPromptBanner: false));
  }

  /// Sets whether captures and recorded clips on Web auto-download to the browser Downloads folder.
  void setWebAutoDownloadCaptures(bool enabled) {
    if (_currentState.webAutoDownloadCaptures == enabled) {
      return;
    }
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    _setState(_currentState.copyWith(webAutoDownloadCaptures: enabled));
  }

  /// Enables or disables automatic close-focus lens handoff (`Auto Macro`).
  ///
  /// Turning `Auto Macro` off while a close-focus handoff is active immediately
  /// restores the photographer's origin optical lens.
  void setAutoMacroEnabled(bool enabled) {
    if (_currentState.autoMacroEnabled == enabled) {
      return;
    }
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    _macroHandoffConditionSince = null;
    _setState(_currentState.copyWith(autoMacroEnabled: enabled));
    if (!enabled) {
      final returnFocalMm = _macroHandoffReturnFocalMm;
      final returnCameraId = _macroHandoffReturnCameraId;
      _macroHandoffReturnFocalMm = null;
      _macroHandoffReturnCameraId = null;
      _macroHandoffExitDistanceM = null;
      _resetMacroHandoffGuards();
      if (returnFocalMm != null) {
        final restoreRoute = _currentState.continuousRouteFor(
              returnFocalMm,
              preferredCameraId: returnCameraId,
            ) ??
            _currentState.nativeStopForCamera(returnCameraId) ??
            sessionDefaultFocalStop;
        if (restoreRoute != null) {
          unawaited(
            _routeLensCoalesced(
              restoreRoute,
              isManualUserSelection: false,
            ),
          );
        }
      }
    }
  }

  /// Persists or resets (`null`) the desktop floating HUD normalized `(x, bottom)` position.
  void setFloatingHudPosition((double, double)? normalizedPosition) {
    final clamped = normalizedPosition == null
        ? null
        : (
            normalizedPosition.$1.clamp(0.0, 1.0),
            normalizedPosition.$2.clamp(0.0, 1.0),
          );
    if (_currentState.floatingHudPosition == clamped) {
      return;
    }
    _setState(
      _currentState.copyWith(
        floatingHudPosition: clamped,
        clearFloatingHudPosition: clamped == null,
      ),
    );
  }
}
