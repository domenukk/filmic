part of 'filmic_controller.dart';

/// Monochrome filter, `.cube` LUT export, shutter half-press, camera
/// control zoom, self-timer, drive cycling, and lens flip actions for
/// [FilmicStudioController].
extension FilmicStudioControllerOpticsActionsX on FilmicStudioController {
  static const String _monoFilterHistoryPrefix = 'B&W Filter: ';

  /// Selects a B&W optical contrast glass filter (`None`, `Yellow`, `Orange`, `Red`, `Green`) (S9).
  ///
  /// Delegates spectral Wratten channel weighting to the Rust CPU/GPU grading
  /// pipeline via `FilmRecipe.monoContrastFilter` while keeping the active
  /// monochrome stock's calibrated panchromatic/IR `colorMatrix` intact (and
  /// restoring `activeFilmSimBaselineRecipe.colorMatrix` when cleared to `None`).
  void setMonoContrastFilter(MonoContrastGlassFilter filter) {
    final rustFilter = switch (filter) {
      MonoContrastGlassFilter.none => MonoContrastFilter.none,
      MonoContrastGlassFilter.yellow => MonoContrastFilter.yellow,
      MonoContrastGlassFilter.orange => MonoContrastFilter.orange,
      MonoContrastGlassFilter.red => MonoContrastFilter.red,
      MonoContrastGlassFilter.green => MonoContrastFilter.green,
    };
    final currentRecipe = _currentState.activeRecipe;
    final updatedRecipe = _bridge.applyMonoContrastFilterPreservingMatrix(
      recipe: currentRecipe,
      filter: rustFilter,
      baselineColorMatrix: activeFilmSimBaselineRecipe.colorMatrix,
    );
    final historyLabel = '$_monoFilterHistoryPrefix${filter.label}';
    if (_currentState.filmLabGradesSelectedPhoto) {
      updateRecipe(updatedRecipe, historyLabel: historyLabel);
      return;
    }
    if (currentRecipe.monochromeMode) {
      final sanitized = _bridge.sanitize(updatedRecipe);
      final toneCurves = _bridge.evaluateToneCurves(sanitized);
      final nextHistory = _recordRecipeHistory(
        previousRecipe: currentRecipe,
        nextRecipe: sanitized,
        nextStockId: _currentState.activeStockId,
        nextPushPullStop: _currentState.activePushPullStop,
        explicitLabel: historyLabel,
      );
      final syncedEditDoc = _resolveUpdatedEditDocument(sanitized);
      _setState(
        _currentState.copyWith(
          monoContrastFilter: filter,
          activeRecipe: sanitized,
          activeEditDocument: syncedEditDoc.document,
          clearActiveEditDocument: syncedEditDoc.clear,
          toneCurveSamples: toneCurves,
          editHistory: nextHistory,
          lastExportedDeepLink: _bridge.encodeDeepLink(sanitized),
        ),
      );
    } else {
      final syncedEditDoc = _resolveUpdatedEditDocument(updatedRecipe);
      _setState(
        _currentState.copyWith(
          monoContrastFilter: filter,
          activeRecipe: updatedRecipe,
          activeEditDocument: syncedEditDoc.document,
          clearActiveEditDocument: syncedEditDoc.clear,
        ),
      );
    }
    _userModifiedCameraLookBeforeRestore = true;
    _persistActiveCameraSession();
    refreshLivePreview();
  }

  /// Exports the active recipe look as a 33³ `.cube` 3D LUT file in `exportsDir` (S7b).
  Future<String?> exportActiveRecipeCubeLut() async {
    try {
      final activeRecipe = _currentState.activeRecipe;
      final exportedPath = await _recipeIo.exportLookCubeLutFile(
        recipe: activeRecipe,
        stockId: _currentState.activeStockId,
        recipeName: activeRecipe.name,
      );
      _setState(
        _currentState.copyWith(
          lastSavedFilmicPath: exportedPath,
          captureStatus: CaptureStatusSucceeded(
            summary: 'Exported 3D .cube LUT to $exportedPath',
            processingTimeMs: AppConstants.nominalLutProcessingTimeMs,
          ),
        ),
      );
      return exportedPath;
    } on Object catch (err) {
      _reportIoError('exportActiveRecipeCubeLut', err);
      return null;
    }
  }

  /// Exports the active recipe + stock as a standards-compliant `33³` sRGB `.cube`
  /// 3D LUT via the Rust FRB `exportSrgbRecipeCubeLut` SSOT.
  Future<String?> exportActiveRecipeSrgbCubeLut({
    int dimension = S79GradingBounds.exportCubeLutDimension,
  }) async {
    try {
      final activeRecipe = _currentState.activeRecipe;
      final exportedPath = await _recipeIo.exportSrgbRecipeCubeLutFile(
        recipe: activeRecipe,
        stockId: _currentState.activeStockId,
        recipeName: activeRecipe.name,
        dimension: dimension,
      );
      _setState(
        _currentState.copyWith(
          lastSavedFilmicPath: exportedPath,
          captureStatus: CaptureStatusSucceeded(
            summary: 'Exported $dimension³ .cube LUT to $exportedPath',
            processingTimeMs: AppConstants.nominalLutProcessingTimeMs,
          ),
        ),
      );
      return exportedPath;
    } on Object catch (err) {
      _reportIoError('exportActiveRecipeSrgbCubeLut', err);
      return null;
    }
  }

  /// Exports the active recipe + stock in any supported pro 3D LUT format
  /// (`.cube`, 12-bit `.3dl`, 16-bit Hald PNG, `OCIO v2`, or split 2-LUT
  /// Negative+Print) with optional off-grid numerical QA.
  Future<ExportedLutBundleOutcome?> exportActiveRecipeLutBundle({
    required FrbLutExportFormat format,
    required LutInputSpace inputSpace,
    required rust_ws.OutputColorSpace outputSpace,
    required int dimension,
    required int haldLevel,
    required LutHeaderProfile headerProfile,
    double? sdrHeadroomStops,
    bool runQa = true,
  }) async {
    try {
      final activeRecipe = _currentState.activeRecipe;
      final outcome = await _recipeIo.exportRecipeLutBundleFiles(
        recipe: activeRecipe,
        stockId: _currentState.activeStockId,
        recipeName: activeRecipe.name,
        format: format,
        inputSpace: inputSpace,
        outputSpace: outputSpace,
        dimension: dimension,
        haldLevel: haldLevel,
        headerProfile: headerProfile,
        sdrHeadroomStops: sdrHeadroomStops,
        runQa: runQa,
      );
      _setState(
        _currentState.copyWith(
          lastSavedFilmicPath: outcome.primaryPath,
          captureStatus: CaptureStatusSucceeded(
            summary: '${outcome.summary} · ${outcome.primaryPath}',
            processingTimeMs: AppConstants.nominalLutProcessingTimeMs,
          ),
        ),
      );
      return outcome;
    } on Object catch (err) {
      _reportIoError('exportActiveRecipeLutBundle', err);
      return null;
    }
  }

  /// Sets the transient preview-only out-of-gamut checkerboard warning space.
  ///
  /// Clears `falseColorEnabled` when activating a non-`off` space because False
  /// Color short-circuits the preview overlay stack.
  void setGamutWarningSpace(GamutWarningSpace space) {
    if (_currentState.activeRecipe.gamutWarningSpace == space) {
      return;
    }
    updateRecipe(
      _currentState.activeRecipe.copyWith(
        gamutWarningSpace: space,
        falseColorEnabled: space.isActive ? false : null,
      ),
      recordHistory: false,
    );
  }

  /// Cycles the out-of-gamut check space (`Off` -> `sRGB` -> `Display P3` -> `Rec.2020` -> `Spectral` -> `Off`).
  void cycleGamutWarningSpace() {
    setGamutWarningSpace(
      _nextEnumValue(
        GamutWarningSpace.values,
        _currentState.activeRecipe.gamutWarningSpace,
      ),
    );
  }

  /// Sets the transient preview-only monochrome RGB / Luminance channel view overlay.
  ///
  /// Clears `falseColorEnabled` when activating a non-`off` channel mode because
  /// False Color short-circuits the preview overlay stack.
  void setChannelIsolationMode(ChannelIsolationMode mode) {
    if (_currentState.activeRecipe.channelIsolationMode == mode) {
      return;
    }
    updateRecipe(
      _currentState.activeRecipe.copyWith(
        channelIsolationMode: mode,
        falseColorEnabled: mode.isActive ? false : null,
      ),
      recordHistory: false,
    );
  }

  /// Cycles the monochrome channel view overlay (`Off` -> `R` -> `G` -> `B` -> `Luma` -> `Off`).
  void cycleChannelIsolationMode() {
    setChannelIsolationMode(
      _nextEnumValue(
        ChannelIsolationMode.values,
        _currentState.activeRecipe.channelIsolationMode,
      ),
    );
  }

  /// Triggers an autofocus / rangefinder focus lock action and dispatches
  /// [HapticPattern.afLock] (S8).
  void triggerFocusAction({bool dispatchLiveAutofocus = true}) {
    if (!_currentState.canControlAnyFocus) {
      debugPrint(
        '[FilmicStudioController] triggerFocusAction skipped: camera exposes no focus controls',
      );
      return;
    }
    if (dispatchLiveAutofocus &&
        _currentState.feedSourceMode ==
            CameraFeedSourceMode.webOrDeviceCamera &&
        _cameraService.isLiveCameraStreaming &&
        _currentState.isAutoFocus) {
      if (_currentState.canTapToFocus) {
        final hud = _currentState.focusExposureHud;
        final tracked = hud.trackedSubject;
        final target = hud.focusReticleNormalized ??
            ((tracked != null && tracked.trackingLocked)
                ? Offset(tracked.centerXNorm, tracked.centerYNorm)
                : const Offset(
                    LayoutConstants.verticalCenterRatio,
                    LayoutConstants.verticalCenterRatio,
                  ));
        unawaited(tapFocusAndMeterAt(target));
      } else if (_currentState.canLockAeOrAf) {
        prepareShutterHalfPress();
      }
    }
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.afLock));
    final knownM = _currentState.focusExposureHud.halFocusDistanceM ??
        (_currentState.feedSourceMode ==
                    CameraFeedSourceMode.calibrationBench ||
                !_currentState.isAutoFocus
            ? _currentState.focusDistanceM
            : null);
    final summary = knownM == null
        ? StringConstants.focusHudAfLockedSemantics
        : '${StringConstants.focusLockedSummaryPrefix}${AppConstants.isInfinityFocus(knownM) ? '∞' : '${knownM.toStringAsFixed(2)} m'}';
    _setState(
      _currentState.copyWith(
        captureStatus: CaptureStatusSucceeded(
          summary: summary,
          processingTimeMs: _focusLockSummaryProcessingTimeMs,
        ),
      ),
    );
  }

  /// Pre-locks autofocus and auto-exposure on shutter button touch-down (`onTapDown`)
  /// so `captureStillPhoto` executes with minimal shutter-to-grab latency.
  /// When no explicit focus point is selected, resolves smart default focus (detected
  /// face or frame center `(0.5, 0.5)`) via shared Rust sensor mapping.
  void prepareShutterHalfPress() {
    final hud = _currentState.focusExposureHud;
    if (_currentState.isAutoFocus &&
        !hud.aeAfLocked &&
        hud.focusReticleNormalized == null &&
        _currentState.canTapFocusOrMeter) {
      final tracked = hud.trackedSubject;
      final region = (tracked != null && tracked.trackingLocked)
          ? _mapNormalizedPointToSensorRegion(
              Offset(tracked.centerXNorm, tracked.centerYNorm),
            )
          : (hud.lastMappedSensorRegion ??
              _mapNormalizedPointToSensorRegion(
                const Offset(
                  LayoutConstants.verticalCenterRatio,
                  LayoutConstants.verticalCenterRatio,
                ),
              ));
      _setState(
        _currentState.copyWith(
          focusExposureHud: hud.copyWith(lastMappedSensorRegion: region),
        ),
      );
      if (_currentState.feedSourceMode ==
          CameraFeedSourceMode.webOrDeviceCamera) {
        unawaited(
          _cameraService.setFocusMeteringPoint(
            normX: region.normX,
            normY: region.normY,
            sensorLeft: region.left,
            sensorTop: region.top,
            sensorRight: region.right,
            sensorBottom: region.bottom,
            continuousTracking: true,
          ),
        );
      }
    }
    if (_currentState.feedSourceMode ==
            CameraFeedSourceMode.webOrDeviceCamera &&
        _currentState.canReleaseShutter &&
        _currentState.canLockAeOrAf &&
        !_isCapturingStill &&
        !_currentState.isRecordingVideo &&
        _currentState.captureMode != CaptureMode.video) {
      unawaited(_cameraService.prepareShutterHalfPress());
    }
  }

  /// Handles a hardware half-press focus event (`KEYCODE_FOCUS` or iOS Camera Control):
  /// pre-locks sensor AF/AE and updates focus lock HUD feedback.
  Future<void> triggerHardwareShutterHalfPress() async {
    prepareShutterHalfPress();
    triggerFocusAction(dispatchLiveAutofocus: false);
  }

  /// Applies a zoom chosen on the hardware Camera Control slider (`iOS 18+`).
  ///
  /// [relativeZoom] is relative to the main camera (`1.0` = main lens), so the
  /// same slider position always frames the same focal length whichever
  /// physical camera is streaming; lens switches and digital crop go through
  /// the same routing as the on-screen zoom controls.
  Future<void> applyCameraControlZoom(double relativeZoom) async {
    final mainEquivMm = _currentState.defaultFocalStop?.equivalentFocalMm;
    if (!relativeZoom.isFinite ||
        relativeZoom <= 0.0 ||
        mainEquivMm == null ||
        mainEquivMm <= 0.0) {
      return;
    }
    final nextRoute = _currentState.continuousRouteFor(
      mainEquivMm * relativeZoom,
      preferredCameraId: _currentState.focusExposureHud.activePhysicalCameraId,
    );
    if (nextRoute == null) {
      return;
    }
    _hasUserSelectedLens = true;
    await routeLensLatestWins(nextRoute);
  }

  /// Selects the film stock at [index] of the catalog, as picked on the
  /// hardware Camera Control film picker (`iOS 18+`).
  void selectCameraControlFilmStock(int index) {
    final catalog = _currentState.filmStockCatalog;
    if (index < 0 || index >= catalog.length) {
      return;
    }
    final stockId = catalog[index].id;
    if (stockId != _currentState.activeStockId) {
      selectFilmStock(stockId);
    }
    if (_currentState.activeStockId != stockId) {
      // The stock is locked for the loaded roll: move the picker back.
      _lastSyncedCameraControls = null;
      _scheduleCameraControlsSyncIfNeeded(null, _currentState);
    }
  }

  /// Camera Control overlay layout and values for [s], or `null` while no lens
  /// stops are known.
  CameraControlsConfig? _cameraControlsConfigFor(FilmicStudioState s) {
    final stops = s.focalStops;
    final mainEquivMm = s.defaultFocalStop?.equivalentFocalMm;
    final bounds = continuousFocalBounds(stops);
    if (bounds == null || mainEquivMm == null || mainEquivMm <= 0.0) {
      return null;
    }
    final catalog = s.filmStockCatalog;
    final stockIndex = catalog.indexWhere((p) => p.id == s.activeStockId);
    return CameraControlsConfig(
      zoomMin: bounds.minFocalMm / mainEquivMm,
      zoomMax: bounds.maxFocalMm / mainEquivMm,
      zoomStops: <double>[
        for (final stop in stops)
          if (stop.isNativeStop) stop.equivalentFocalMm / mainEquivMm,
      ],
      zoomValue:
          s.effectiveLensFocalMm.clamp(bounds.minFocalMm, bounds.maxFocalMm) /
              mainEquivMm,
      evMin: minHudExposureBiasEv,
      evMax: maxHudExposureBiasEv,
      evValue: s.activeRecipe.exposureCompensation.clamp(
        minHudExposureBiasEv,
        maxHudExposureBiasEv,
      ),
      filmStockNames: <String>[for (final preset in catalog) preset.name],
      filmStockIndex: stockIndex < 0 ? 0 : stockIndex,
    );
  }

  /// Queues one Camera Control sync for the end of the current event-loop turn
  /// when [next] changed anything the overlay shows.
  void _scheduleCameraControlsSyncIfNeeded(
    FilmicStudioState? prev,
    FilmicStudioState next,
  ) {
    if (_cameraControlsSyncQueued ||
        (prev != null &&
            prev.lensFocalMm == next.lensFocalMm &&
            prev.activeStockId == next.activeStockId &&
            prev.activeRecipe.exposureCompensation ==
                next.activeRecipe.exposureCompensation &&
            identical(prev.filmStockCatalog, next.filmStockCatalog) &&
            identical(prev.hardwareCapabilities, next.hardwareCapabilities))) {
      return;
    }
    _cameraControlsSyncQueued = true;
    scheduleMicrotask(() {
      _cameraControlsSyncQueued = false;
      if (_session == null) {
        return;
      }
      final current = _currentStateOrNull;
      if (current == null) {
        return;
      }
      final config = _cameraControlsConfigFor(current);
      if (config == null || config == _lastSyncedCameraControls) {
        return;
      }
      _lastSyncedCameraControls = config;
      unawaited(_cameraService.syncCameraControls(config));
    });
  }

  /// Sets the viewfinder crop magnification relative to the streaming camera.
  Future<void> updateCameraControlZoom(double zoomFactor) async {
    if (!zoomFactor.isFinite || zoomFactor <= 0.0) {
      return;
    }
    final clampedZoom = zoomFactor.clamp(
      LayoutConstants.unscaledCropFactor,
      LayoutConstants.maxViewfinderCropScale,
    );
    final baseEquivMm = _currentState.streamingCameraEquivalentFocalMm > 0.0
        ? _currentState.streamingCameraEquivalentFocalMm
        : (_currentState.defaultFocalStop?.equivalentFocalMm ??
            _currentState.effectiveLensFocalMm);
    final nextRoute = _currentState.continuousRouteFor(
      baseEquivMm * clampedZoom,
      preferredCameraId: _currentState.focusExposureHud.activePhysicalCameraId,
    );
    if (nextRoute != null) {
      _hasUserSelectedLens = true;
      await routeLensLatestWins(nextRoute);
      return;
    }
    await _cameraService.setZoomFactor(clampedZoom);
  }

  /// Cycles the shutter self-timer (`Off` -> `3s` -> `10s` -> `Off`).
  void cycleSelfTimer() {
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    _setState(
      _currentState.copyWith(
        selfTimer:
            _nextEnumValue(SelfTimerDuration.values, _currentState.selfTimer),
      ),
    );
  }

  /// Cycles still photo drive / format modes supported by the active sensor.
  void cycleDriveCaptureMode() {
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    final driveModes = CaptureMode.availableStillModes(
      supportsRawSensor: _currentState.hardwareCapabilities.supportsRawSensor,
      isCalibrationBench:
          _currentState.feedSourceMode == CameraFeedSourceMode.calibrationBench,
    );
    final normalizedCurrent = _currentState.captureMode == CaptureMode.photo &&
            driveModes.contains(CaptureMode.singleRawDng)
        ? CaptureMode.singleRawDng
        : _currentState.captureMode;
    final currentIdx = driveModes.indexOf(normalizedCurrent);
    final nextIdx = currentIdx < 0 ? 0 : (currentIdx + 1) % driveModes.length;
    setCaptureMode(driveModes[nextIdx]);
  }

  /// Flips between back and front camera modules when supported.
  Future<void> flipCameraLensFacing() async {
    final recording = _currentState.recordingState;
    if (recording is RecordingArming || recording is RecordingFinalizing) {
      return;
    }
    // Only a real (native) recording restricts the flip; the Calibration
    // Bench's simulated recording can always switch.
    if (_cameraService.isRecordingVideo &&
        !_cameraService.supportsCameraSwitchWhileRecording) {
      return;
    }
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    clearFailedCaptureStatus();
    final priorSwitch = _activeCameraSwitchFuture;
    if (priorSwitch != null) {
      await priorSwitch;
    }
    final activeGrab = _activeHardwareGrabCompleter;
    if (activeGrab != null) {
      await activeGrab.future;
    }
    final currentCaps = _currentState.hardwareCapabilities;
    final nextFacing = currentCaps.lensFacing == CameraLensFacing.front
        ? CameraLensFacing.back
        : CameraLensFacing.front;
    if (nextFacing == CameraLensFacing.front) {
      _savedRearCameraLensFocalMm = _currentState.effectiveLensFocalMm;
    }

    if (_currentState.feedSourceMode == CameraFeedSourceMode.calibrationBench) {
      _focusTapEpoch += 1;
      _clearAfLockTrackingState();
      _macroHandoffReturnFocalMm = null;
      _macroHandoffReturnCameraId = null;
      _sessionDefaultMainCameraId = null;
      _hardwareActivePhysicalCameraId = null;
      _userPinnedNonDefaultLens = false;
      _isSubjectTrackerLatched = false;
      _bridge.resetAfSubjectTracker();
      if (_currentState.focusExposureHud.isMfDialActive ||
          _currentState.focusExposureHud.activeLoupe !=
              FocusLoupeMagnification.off ||
          _peakingSensitivityBeforeLoupe != null) {
        endManualFocusGesture();
      }
      final flippedState = _currentState.copyWith(
        hardwareCapabilities: currentCaps.copyWith(lensFacing: nextFacing),
        focusExposureHud: _resetHudForCameraFlip(),
      );
      final nextStop = _focalStopForFlip(nextFacing, flippedState);
      _setState(
        flippedState.copyWith(
          lensFocalMm: nextStop?.framedFocalMm,
          clearLensFocalMm: nextStop == null,
        ),
      );
      syncCameraStateAfterHardwareSwitch(isCameraFlip: true);
      _refreshViewfinder();
      return;
    }

    final alternateSpec = currentCaps.physicalCameras
        .where(
          (spec) =>
              spec.lensFacing == nextFacing ||
              (currentCaps.lensFacing == CameraLensFacing.external &&
                  currentCaps.cameraId != null &&
                  spec.cameraId != currentCaps.cameraId),
        )
        .firstOrNull;

    final switchCompleter = Completer<void>();
    _activeCameraSwitchFuture = switchCompleter.future;
    var switched = false;
    try {
      switched = await _cameraService.switchCamera();
      if (!switched && alternateSpec != null) {
        switched =
            await _cameraService.selectPhysicalCamera(alternateSpec.cameraId);
      }
    } finally {
      if (identical(_activeCameraSwitchFuture, switchCompleter.future)) {
        _activeCameraSwitchFuture = null;
      }
      if (!switchCompleter.isCompleted) {
        switchCompleter.complete();
      }
    }
    if (!switched) {
      return;
    }
    // Drop frames of the previous camera only once the switch happened, so a
    // refused switch never blanks the viewfinder.
    _cameraSwitchEpoch += 1;
    _cameraSwitchStartedAt = DateTime.now();
    _lastLiveCameraFrame = null;
    _pendingLiveCameraFrame = null;
    _focusTapEpoch += 1;
    _clearAfLockTrackingState();
    _macroHandoffReturnFocalMm = null;
    _macroHandoffReturnCameraId = null;
    _sessionDefaultMainCameraId = null;
    _userPinnedNonDefaultLens = false;
    _isSubjectTrackerLatched = false;
    _bridge.resetAfSubjectTracker();
    if (_currentState.focusExposureHud.isMfDialActive ||
        _currentState.focusExposureHud.activeLoupe !=
            FocusLoupeMagnification.off ||
        _peakingSensitivityBeforeLoupe != null) {
      endManualFocusGesture();
    }

    final serviceCaps = _cameraService.capabilities;
    final baseCaps = serviceCaps.hasCameraHardware ? serviceCaps : currentCaps;
    final resolvedCameraId = serviceCaps.activePhysicalCameraId ??
        serviceCaps.cameraId ??
        alternateSpec?.cameraId ??
        baseCaps.cameraId;
    _sessionDefaultMainCameraId = resolvedCameraId;
    _hardwareActivePhysicalCameraId = resolvedCameraId;
    final updatedCaps = baseCaps.lensFacing == nextFacing
        ? baseCaps
        : baseCaps.copyWith(
            lensFacing: nextFacing,
            cameraId: resolvedCameraId,
          );
    final probedPhysicalCameras = _probePhysicalCameras(updatedCaps);
    final probedApertures = _probeCameraApertures(updatedCaps);
    final flipAperture = updatedCaps.apertureFNumber ??
        (resolvedCameraId != null ? probedApertures[resolvedCameraId] : null);
    _setState(
      _withCurrentLivePreviewSurface(
        _currentState.copyWith(
          hardwareCapabilities: updatedCaps,
          availablePhysicalCameras: probedPhysicalCameras,
          cameraApertureFNumbers: probedApertures,
          liveApertureFNumber: flipAperture,
          clearLiveApertureFNumber: flipAperture == null,
          focusExposureHud: _resetHudForCameraFlip(
            activePhysicalCameraId: resolvedCameraId,
          ),
        ),
      ),
    );
    final nextStop = _focalStopForFlip(nextFacing, _currentState);
    final stopMatchesHardwareInventory = nextStop != null &&
        (updatedCaps.physicalCameras.isEmpty
            ? nextStop.physicalCameraId == resolvedCameraId
            : updatedCaps.physicalCameras.any(
                (spec) => spec.cameraId == nextStop.physicalCameraId,
              ));
    final willSwitchInRouting = stopMatchesHardwareInventory &&
        nextStop.physicalCameraId != resolvedCameraId;
    if (stopMatchesHardwareInventory) {
      await routeLensLatestWins(nextStop);
    } else if (nextStop != null) {
      _setState(
        _currentState.copyWith(lensFocalMm: nextStop.framedFocalMm),
      );
    }
    if (_currentState.activeLensRoute == null) {
      unawaited(
          _cameraService.setZoomFactor(LayoutConstants.unscaledCropFactor));
    }
    if (!willSwitchInRouting ||
        _currentState.focusExposureHud.activePhysicalCameraId !=
            nextStop.physicalCameraId) {
      syncCameraStateAfterHardwareSwitch(isCameraFlip: true);
    }
  }

  FocusExposureHudState _resetHudForCameraFlip({
    String? activePhysicalCameraId,
  }) =>
      _currentState.focusExposureHud.copyWith(
        activePhysicalCameraId: activePhysicalCameraId ??
            _currentState.focusExposureHud.activePhysicalCameraId,
        clearFocusReticle: true,
        loupeCenterNormalized: const Offset(
          LayoutConstants.verticalCenterRatio,
          LayoutConstants.verticalCenterRatio,
        ),
        afLocked: false,
        afFailed: false,
        aeAfLocked: false,
        hardwareAfState: HardwareAfState.inactive,
        clearTrackedSubject: true,
        clearTrackingAnchor: true,
        clearLastMappedSensorRegion: true,
      );

  /// Focal stop to show after flipping to [nextFacing] (resolved against [flipped], the state
  /// already holding the new camera inventory): the front camera opens on its widest stop;
  /// flipping back restores the rear focal that was active before the flip.
  LensRoute? _focalStopForFlip(
    CameraLensFacing nextFacing,
    FilmicStudioState flipped,
  ) {
    if (nextFacing == CameraLensFacing.front) {
      return flipped.focalStops.firstOrNull;
    }
    return flipped.continuousRouteFor(_savedRearCameraLensFocalMm);
  }
}
