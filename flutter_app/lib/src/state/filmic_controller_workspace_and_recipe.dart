part of 'filmic_controller.dart';

const double _defaultCyclePeakingSensitivity = 0.5;

/// Workspace navigation, viewfinder grid/scope/scene controls, film stock
/// selection, and active [FilmRecipe] update orchestration for
/// [FilmicStudioController].
extension FilmicStudioControllerWorkspaceAndRecipeX on FilmicStudioController {
  /// Clears any lingering [CaptureStatusFailed] state back to [CaptureStatusIdle].
  void clearFailedCaptureStatus() {
    _disarmErrorStatusTimer();
    final current = _currentStateOrNull;
    if (current != null && current.captureStatus is CaptureStatusFailed) {
      _setState(current.copyWith(captureStatus: const CaptureStatusIdle()));
    }
  }

  /// Dismisses the persisted [FilmicStudioState.lastCaptureFailureMessage]
  /// shown in Camera Settings diagnostics.
  void clearLastCaptureFailure() {
    final current = _currentStateOrNull;
    if (current != null && current.lastCaptureFailureMessage != null) {
      _setState(current.copyWith(clearLastCaptureFailureMessage: true));
    }
  }

  /// Switches the active top-level workspace tab.
  ///
  /// Leaving Film Lab while a Darkroom photo is being edited commits the edit
  /// and restores the camera look, so photo-edit mode can never leak into the
  /// camera or other workspaces.
  void selectWorkspace(WorkspaceTab tab) {
    _clearActiveSnackBars();
    if (tab != WorkspaceTab.viewfinder) {
      if (_currentState.focusExposureHud.isMfDialActive ||
          _currentState.focusExposureHud.activeLoupe !=
              FocusLoupeMagnification.off ||
          _peakingSensitivityBeforeLoupe != null) {
        endManualFocusGesture();
      }
      _horizonSettleTimer?.cancel();
      _horizonSettleTimer = null;
      if (_isShutterAnimating) {
        setShutterAnimationActive(false);
      }
    }
    if (_currentState.filmLabGradesSelectedPhoto &&
        tab != WorkspaceTab.filmLab) {
      finishPhotoEdit(keepChanges: true, returnTo: tab);
      return;
    }
    final prevWorkspace = _currentState.activeWorkspace;
    _setState(
      _currentState.copyWith(
        activeWorkspace: tab,
        clearDetectedViewfinderQr: tab != WorkspaceTab.viewfinder,
        captureStatus: _currentState.captureStatus is CaptureStatusFailed
            ? const CaptureStatusIdle()
            : _currentState.captureStatus,
      ),
    );
    if (tab == WorkspaceTab.darkroom) {
      final selected = _currentState.selectedCapture;
      if (selected != null &&
          (!selected.hasLoadedPreview ||
              _needsManifestScopesHydration(selected))) {
        unawaited(ensureCapturePreviewLoaded(selected.id));
      }
    }
    if (tab == WorkspaceTab.viewfinder &&
        prevWorkspace != WorkspaceTab.viewfinder) {
      setShutterAnimationActive(false);
      final latestGravity = _lastGravityReading;
      if (latestGravity != null) {
        updateGravity(latestGravity);
      }
      _refreshViewfinder();
    }
  }

  void _clearActiveSnackBars() {
    final rootElement = WidgetsBinding.instance.rootElement;
    if (rootElement == null) {
      return;
    }
    void visit(Element element) {
      if (element is StatefulElement &&
          element.state is ScaffoldMessengerState) {
        (element.state as ScaffoldMessengerState).clearSnackBars();
        return;
      }
      element.visitChildren(visit);
    }

    visit(rootElement);
  }

  /// Switches the active section in the Film Lab workspace.
  void selectFilmLabSection(FilmLabSection section) {
    _flushDeferredEditDocumentResyncIfNeeded();
    if (section == FilmLabSection.toneCurves &&
        (_deepLinkDebounceTimer?.isActive ?? false)) {
      _setState(
        _currentState.copyWith(
          activeFilmLabSection: section,
          toneCurveSamples: _bridge.evaluateToneCurves(
            _currentState.activeRecipe,
          ),
        ),
      );
      return;
    }
    _setState(_currentState.copyWith(activeFilmLabSection: section));
  }

  /// Selects which physical manual dial is focused on the rotary wheel.
  void selectManualDial(ManualDialParameter dial) {
    if (dial != ManualDialParameter.focusDistance &&
        _currentState.focusExposureHud.isMfDialActive) {
      endManualFocusGesture();
    }
    _setState(_currentState.copyWith(activeDial: dial));
  }

  /// Opens or closes the viewfinder Manual Dials strip, keeping the `MF`
  /// focus loupe synchronized when closing.
  void setShowManualDials(bool show) {
    if (_currentState.showManualDials == show) {
      return;
    }
    if (!show && _currentState.focusExposureHud.isMfDialActive) {
      endManualFocusGesture();
    }
    _setState(_currentState.copyWith(showManualDials: show));
  }

  /// Toggles the viewfinder Manual Dials strip open/closed.
  void toggleManualDials() =>
      setShowManualDials(!_currentState.showManualDials);

  /// Selects the shutter capture / drive mode.
  void selectCaptureMode(CaptureMode mode) => setCaptureMode(mode);

  /// Cycles the optical viewfinder framing grid overlay.
  void cycleGridMode() => selectGridMode(
    _nextEnumValue(ViewfinderGridMode.values, _currentState.gridMode),
  );

  /// Sets a specific viewfinder grid overlay mode.
  void selectGridMode(ViewfinderGridMode mode) =>
      _setState(_currentState.copyWith(gridMode: mode));

  /// Selects a device-specific focal stop on the lens selector (`S3`).
  void selectFocalStop(LensRoute stop) {
    _hasUserSelectedLens = true;
    _isPinchGestureActive = false;
    _pinchStartFocalMm = null;
    unawaited(routeLensLatestWins(stop));
  }

  /// Selects the scope HUD display mode (`DUAL`, `HIST`, `WAVE`, `MINI`).
  void selectScopeDisplayMode(ScopeDisplayMode mode) =>
      _setState(_currentState.copyWith(scopeDisplayMode: mode));

  /// Cycles through available [ScopeDisplayMode]s, enabling live scopes on the
  /// Viewfinder when transitioning to an active scope mode and hiding them on `Off`.
  void cycleScopeDisplayMode() {
    final nextMode = _nextEnumValue(
      ScopeDisplayMode.values,
      _currentState.scopeDisplayMode,
    );
    _setState(
      _currentState.copyWith(
        scopeDisplayMode: nextMode,
        showLiveScopes: nextMode != ScopeDisplayMode.minimalHud,
      ),
    );
  }

  /// Selects the synthetic optical test scene and refreshes the viewfinder.
  void selectScenePreset(SyntheticScenePreset scene) {
    final hud = _currentState.focusExposureHud;
    final resetSceneTrack = hud.focusReticleNormalized == null;
    if (!hud.aeAfLocked) {
      _afLockedDistanceM = null;
      _afLockedPeakSharpness = null;
    }
    _setState(
      _currentState.copyWith(
        scenePreset: scene,
        focusExposureHud: hud.copyWith(
          afLocked: hud.aeAfLocked ? hud.afLocked : false,
          afFailed: false,
          hardwareAfState: hud.aeAfLocked
              ? hud.hardwareAfState
              : (hud.focusReticleNormalized != null && _currentState.isAutoFocus
                    ? HardwareAfState.activeScan
                    : HardwareAfState.inactive),
          clearTrackedSubject: resetSceneTrack,
          clearTrackingAnchor: resetSceneTrack,
        ),
      ),
    );
    recomputeBoundedAutoExposure();
    _refreshViewfinder();
    _scheduleOpticalAfReconvergence(routeEpoch: _lensRouteCallEpoch);
  }

  /// Selects the Auto White Balance algorithm and re-evaluates AWB & scopes
  /// directly from the live viewfinder 24-bit BMP (or RGB8) frame in Rust.
  void selectAwbAlgorithm(AwbAlgorithm algorithm) {
    _setState(_currentState.copyWith(awbAlgorithm: algorithm));
    final frame = _currentState.liveFrame;
    if (frame == null) {
      _refreshViewfinder();
      return;
    }
    final useAsyncOffload =
        !isNativeRustOffloadSynchronous &&
        !_captureWorker.runsSynchronouslyInTests;
    if (useAsyncOffload) {
      unawaited(_recomputeAwbScopesOffThread(frame, algorithm));
      return;
    }
    _applyRecomputedAwbScopes(frame, _computeAwbScopesSync(frame, algorithm));
  }

  /// Toggles between Live Camera and Calibration Bench.
  Future<void> toggleFeedSourceMode() async {
    final nextMode =
        _currentState.feedSourceMode == CameraFeedSourceMode.webOrDeviceCamera
        ? CameraFeedSourceMode.calibrationBench
        : CameraFeedSourceMode.webOrDeviceCamera;
    await selectFeedSourceMode(nextMode);
  }

  /// Steps to the next (`direction > 0`) or previous film stock in the
  /// catalog, wrapping around; used by the viewfinder swipe gesture and keyboard shortcuts.
  void stepFilmStock(int direction, {bool triggerHaptic = true}) {
    final catalog = _currentState.filmStockCatalog;
    if (catalog.isEmpty ||
        direction == 0 ||
        (!_currentState.filmLabGradesSelectedPhoto &&
            _currentState.filmRollSession.isStockLocked)) {
      return;
    }
    final currentIdx = catalog.indexWhere(
      (p) => p.id == _currentState.activeStockId,
    );
    final base = currentIdx < 0 ? 0 : currentIdx;
    final next = (base + direction.sign + catalog.length) % catalog.length;
    if (triggerHaptic) {
      unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    }
    selectFilmStock(catalog[next].id);
  }

  /// Loads a canonical [FilmStockId] preset from Rust, adopting its calibrated
  /// `defaultExposureEv` and `awbShiftKelvin`/`awbShiftTint` unless manually overridden.
  ///
  /// When an S10 film roll is active (`state.filmRollSession.isStockLocked`),
  /// switching to a different stock is a no-op because the stock is locked for the roll,
  /// UNLESS the user is currently editing an individual photo in `FilmLabWorkspace`.
  void selectFilmStock(
    FilmStockId stockId, {
    String? historyLabel,
    bool recordHistory = true,
    bool? preserveExposureCompensation,
  }) {
    if (!_currentState.filmLabGradesSelectedPhoto &&
        _currentState.filmRollSession.isStockLocked &&
        stockId != _currentState.filmRollSession.lockedStockId) {
      return;
    }
    if (_currentState.customLutSummary != null ||
        _activeCustomCubeLutRawText != null ||
        _currentState.activeSavedCubeLutId != null) {
      _clearEngineCustomLut(context: 'selectFilmStock');
    }
    final previousRecipe = _currentState.activeRecipe;
    final preset = _bridge.presetForStock(stockId);
    final isGradingPhoto = _currentState.filmLabGradesSelectedPhoto;
    final isExplicitReset = preserveExposureCompensation == false;
    final keepEv = isExplicitReset
        ? false
        : (isGradingPhoto
              ? true
              : (preserveExposureCompensation ??
                    _currentState.hasManualEvOverride));
    final keepWb = isExplicitReset
        ? false
        : (isGradingPhoto ? true : _currentState.hasManualWbOverride);
    if (isGradingPhoto) {
      _photoEditFilmSimBaselineRecipe = null;
    } else {
      _activeFilmSimBaselineRecipe = preset.recipe;
    }
    final existingEditDoc = _flushedActiveEditDocument();
    _clearDeferredEditDocResyncTracking();
    final hadResetPrintFrame =
        isExplicitReset &&
        (existingEditDoc?.modifiers.any(
              (m) => m.kind == ModifierKind.printFrame,
            ) ??
            false);
    final switchedEditDoc = !isExplicitReset && existingEditDoc != null
        ? switchDocumentStockPreservingLayers(
            doc: existingEditDoc,
            newStockRecipe: preset.recipe,
          )
        : null;
    final keepSwitchedEditDoc =
        switchedEditDoc != null && switchedEditDoc.modifiers.isNotEmpty;
    final nextEditDoc = keepSwitchedEditDoc ? switchedEditDoc : null;
    final clearEditDoc = !keepSwitchedEditDoc;
    final nextModifiersBypassed = keepSwitchedEditDoc
        ? _currentState.modifiersBypassed
        : false;
    final mergedRecipe = keepSwitchedEditDoc
        ? compilePhotoEditDocument(
            doc: _currentState.modifiersBypassed
                ? clearDocumentModifiers(
                    doc: switchedEditDoc,
                    isStockLocked: false,
                  )
                : switchedEditDoc,
          )
        : (isGradingPhoto && !isExplicitReset
              ? preset.recipe.applyFilmSimPreservingRawDevelop(
                  _currentState.activeRecipe,
                )
              : preset.recipe.copyWith(
                  exposureCompensation: keepEv
                      ? _currentState.activeRecipe.exposureCompensation
                      : preset.recipe.defaultExposureEv,
                  smartAwb: keepWb
                      ? _currentState.activeRecipe.smartAwb
                      : preset.recipe.smartAwb,
                  awbShiftKelvin: keepWb
                      ? _currentState.activeRecipe.awbShiftKelvin
                      : preset.recipe.awbShiftKelvin,
                  awbShiftTint: keepWb
                      ? _currentState.activeRecipe.awbShiftTint
                      : preset.recipe.awbShiftTint,
                  temperature: keepWb
                      ? _currentState.activeRecipe.temperature
                      : preset.recipe.temperature,
                  tint: keepWb
                      ? _currentState.activeRecipe.tint
                      : preset.recipe.tint,
                  iso: (!isGradingPhoto && _currentState.isAutoExposure)
                      ? preset.isoNative
                      : _currentState.activeRecipe.iso,
                  exposureTimeNs: isGradingPhoto
                      ? _currentState.activeRecipe.exposureTimeNs
                      : preset.recipe.exposureTimeNs,
                  desqueezeRatio: isGradingPhoto
                      ? _currentState.activeRecipe.desqueezeRatio
                      : preset.recipe.desqueezeRatio,
                  falseColorEnabled:
                      _currentState.activeRecipe.falseColorEnabled,
                  zebraStripesEnabled:
                      _currentState.activeRecipe.zebraStripesEnabled,
                  peakingSensitivity:
                      _currentState.activeRecipe.peakingSensitivity,
                  peakingColor: _currentState.activeRecipe.peakingColor,
                  gamutWarningSpace:
                      _currentState.activeRecipe.gamutWarningSpace,
                  channelIsolationMode:
                      _currentState.activeRecipe.channelIsolationMode,
                  framingMask: _currentState.activeRecipe.framingMask,
                  framingMaskMode: _currentState.activeRecipe.framingMaskMode,
                ));
    _recipeBeforePushPull = null;
    final sanitized = _bridge.sanitize(mergedRecipe);
    final nextHistory = recordHistory
        ? _recordRecipeHistory(
            previousRecipe: previousRecipe,
            nextRecipe: sanitized,
            nextStockId: stockId,
            nextPushPullStop: FilmPushPullStop.boxSpeed,
            explicitLabel: historyLabel ?? 'Stock: ${preset.name}',
          ).withCurrentCustomLut(
            CustomLutSessionSnapshot(
              mixStrength: _currentState.proStudioPrefs.customLutMixStrength,
            ),
          )
        : _currentState.editHistory;
    final nextHud = isGradingPhoto
        ? _currentState.focusExposureHud
        : _currentState.focusExposureHud.copyWith(
            exposureBiasEv: sanitized.exposureCompensation.clamp(
              minHudExposureBiasEv,
              maxHudExposureBiasEv,
            ),
          );
    final nextMonoFilter = isGradingPhoto
        ? _currentState.monoContrastFilter
        : FilmicStudioController._glassFilterFromRust(
            sanitized.monoContrastFilter,
          );
    final isSyncTest = _captureWorker.runsSynchronouslyInTests;
    final needImmediateCurves =
        isSyncTest ||
        _currentState.activeFilmLabSection == FilmLabSection.toneCurves;
    final toneCurves = needImmediateCurves
        ? _bridge.evaluateToneCurves(sanitized)
        : _currentState.toneCurveSamples;
    _setState(
      _currentState.copyWith(
        activeStockId: stockId,
        activePushPullStop: FilmPushPullStop.boxSpeed,
        activeRecipe: sanitized,
        activeEditDocument: nextEditDoc,
        clearActiveEditDocument: clearEditDoc,
        modifiersBypassed: nextModifiersBypassed,
        monoContrastFilter: nextMonoFilter,
        toneCurveSamples: toneCurves,
        editHistory: nextHistory,
        hasManualEvOverride: isGradingPhoto
            ? _currentState.hasManualEvOverride
            : keepEv,
        hasManualWbOverride: isGradingPhoto
            ? _currentState.hasManualWbOverride
            : keepWb,
        focusExposureHud: nextHud,
        clearCustomLutSummary: true,
        clearActiveSavedCubeLutId: true,
        lastExportedDeepLink: isSyncTest
            ? _bridge.encodeDeepLink(sanitized)
            : null,
      ),
    );
    if (!isSyncTest) {
      _deepLinkDebounceTimer?.cancel();
      _deepLinkDebounceTimer = Timer(
        FilmicStudioController._deepLinkDebounceDuration,
        () {
          if (_session == null) {
            return;
          }
          final latest = _currentState.activeRecipe;
          final deferredCurves = needImmediateCurves
              ? _currentState.toneCurveSamples
              : _bridge.evaluateToneCurves(latest);
          _setState(
            _currentState.copyWith(
              toneCurveSamples: deferredCurves,
              lastExportedDeepLink: _bridge.encodeDeepLink(latest),
            ),
          );
        },
      );
    }
    if (!isGradingPhoto) {
      if (!keepEv ||
          (sanitized.exposureCompensation - previousRecipe.exposureCompensation)
                  .abs() >
              LayoutConstants.fineFloatComparisonEpsilon) {
        unawaited(_dispatchExposureBiasLatestWins(nextHud.exposureBiasEv));
      }
      _syncLiveCameraWhiteBalanceLockFromRecipe(
        previousRecipe: previousRecipe,
        nextRecipe: sanitized,
      );
      _userModifiedCameraLookBeforeRestore = true;
      _persistActiveCameraSession();
    }
    if (hadResetPrintFrame) {
      setPhotoFramePreset(PhotoFramePreset.off);
    }
    _refreshViewfinder();
  }

  /// Cycles to the next (or previous) film stock in the catalog.
  void cycleFilmStock({bool forward = true}) =>
      stepFilmStock(forward ? 1 : -1, triggerHaptic: false);

  /// Selects the previous film stock in the catalog.
  void selectPreviousFilmStock() => cycleFilmStock(forward: false);

  /// Selects the next film stock in the catalog.
  void selectNextFilmStock() => cycleFilmStock(forward: true);

  /// Updates the active [FilmRecipe], sanitizes it in Rust, recomputes tone curves, and re-grades.
  void updateRecipe(
    FilmRecipe updated, {
    String? historyLabel,
    bool recordHistory = true,
    FrbPhotoEditDocument? editDocumentOverride,
    bool? modifiersBypassedOverride,
    AutoSolveResult? autoSolveResultOverride,
    List<CapturedFrameRecord>? capturedRollOverride,
  }) {
    final previousRecipe = _currentState.activeRecipe;
    final isGradingPhoto = _currentState.filmLabGradesSelectedPhoto;
    final sanitized = _bridge.sanitize(updated);
    _syncPushPullBaselineOnSliderUpdate(previousRecipe, sanitized);
    final nextHistory = recordHistory
        ? _recordRecipeHistory(
            previousRecipe: previousRecipe,
            nextRecipe: sanitized,
            nextStockId: _currentState.activeStockId,
            nextPushPullStop: _currentState.activePushPullStop,
            explicitLabel: historyLabel,
          )
        : _currentState.editHistory;
    final nextManualEvOverride = isGradingPhoto
        ? _currentState.hasManualEvOverride
        : FilmicStudioController._computeHasManualEvOverride(
            sanitized,
            _currentState.activePushPullStop,
          );
    final nextManualWbOverride = isGradingPhoto
        ? _currentState.hasManualWbOverride
        : FilmicStudioController._computeHasManualWbOverride(
            sanitized,
            activeFilmSimBaselineRecipe,
          );
    final syncedEditDoc = _resolveUpdatedEditDocument(
      sanitized,
      editDocumentOverride: editDocumentOverride,
    );
    final isSyncTest = _captureWorker.runsSynchronouslyInTests;
    final needImmediateCurves =
        isSyncTest ||
        _currentState.activeFilmLabSection == FilmLabSection.toneCurves;
    final toneCurves = needImmediateCurves
        ? _bridge.evaluateToneCurves(sanitized)
        : _currentState.toneCurveSamples;
    _setState(
      _currentState.copyWith(
        activeRecipe: sanitized,
        toneCurveSamples: toneCurves,
        editHistory: nextHistory,
        hasManualEvOverride: nextManualEvOverride,
        hasManualWbOverride: nextManualWbOverride,
        lastExportedDeepLink: isSyncTest
            ? _bridge.encodeDeepLink(sanitized)
            : null,
        activeEditDocument: syncedEditDoc.document,
        clearActiveEditDocument: syncedEditDoc.clear,
        modifiersBypassed: modifiersBypassedOverride,
        lastAutoSolveResult: autoSolveResultOverride,
        capturedRoll: capturedRollOverride,
      ),
    );
    if (!isSyncTest) {
      _deepLinkDebounceTimer?.cancel();
      _deepLinkDebounceTimer = Timer(
        FilmicStudioController._deepLinkDebounceDuration,
        () {
          if (_session == null) {
            return;
          }
          final latest = _currentState.activeRecipe;
          final deferredCurves = needImmediateCurves
              ? _currentState.toneCurveSamples
              : _bridge.evaluateToneCurves(latest);
          _setState(
            _currentState.copyWith(
              toneCurveSamples: deferredCurves,
              lastExportedDeepLink: _bridge.encodeDeepLink(latest),
            ),
          );
        },
      );
    }
    if (!_currentState.filmLabGradesSelectedPhoto) {
      _syncLiveCameraExposureBiasFromRecipe(
        previousRecipe: previousRecipe,
        nextRecipe: sanitized,
      );
      _syncLiveCameraWhiteBalanceLockFromRecipe(
        previousRecipe: previousRecipe,
        nextRecipe: sanitized,
      );
      _userModifiedCameraLookBeforeRestore = true;
      _persistActiveCameraSession();
    }
    _refreshViewfinder();
  }

  /// Resets the active recipe to the canonical parameters of the currently selected [FilmStockId].
  void resetRecipeToActiveStockDefault() => selectFilmStock(
    _currentState.activeStockId,
    historyLabel:
        'Reset ${_stockNameForId(_currentState.activeStockId, _currentState.filmStockCatalog)}',
    preserveExposureCompensation: false,
  );

  void _refreshViewfinder() {
    if (_currentState.filmLabGradesSelectedPhoto &&
        (_currentState.selectedCapture != null ||
            _currentState.selectedVideoClip != null)) {
      // Same path in tests and on devices: the edited item takes the new look
      // at once and a compact preview is graded; full resolution is developed
      // once when the edit is committed (finishPhotoEdit).
      _scheduleInteractivePhotoPreviewGrade();
      // Live camera grading is paused while a photo or video is being edited so
      // the shared worker isolate is dedicated to the preview.
      return;
    }
    final nextTime =
        _currentState.simulationTimeSec + AppConstants.viewfinderTimeStepS;
    if (_currentState.feedSourceMode ==
        CameraFeedSourceMode.webOrDeviceCamera) {
      if (_currentState.livePreviewSurface == LivePreviewSurface.gpuCanvas) {
        return;
      }
      if (_currentState.livePreviewSurface ==
              LivePreviewSurface.flutterTexture &&
          !FilmicStudioControllerLivePipelineX.needsLiveBitmapOverlay(
            _currentState,
          ) &&
          _currentState.liveFrame != null &&
          !_captureWorker.runsSynchronouslyInTests &&
          !_currentState.showLiveScopes &&
          !_currentState.showMiniHistogram &&
          !_currentState.showRangefinderHistogram) {
        return;
      }
      // Re-grade the latest camera frame (e.g. after a recipe change); new
      // frames arrive through the preview subscription.
      final cameraFrame =
          (_currentState.liveCameraStatus is LiveCameraStreaming
              ? _cameraService.pollLiveCameraRgbFrame()
              : null) ??
          _lastLiveCameraFrame;
      if (cameraFrame != null) {
        _developLiveFrame(cameraFrame);
      }
      return;
    }

    if (_captureWorker.runsSynchronouslyInTests) {
      _refreshSimulatedViewfinderSync(nextTime);
    } else {
      _scheduleSimulatedViewfinderRefresh();
    }
  }

  /// Sets the horizontal anamorphic streak intensity (`[0.0, 1.0]`).
  void setAnamorphicStreak(double value) {
    final clamped = value.clamp(0.0, 1.0);
    final updated = _currentState.activeRecipe.copyWith(
      flareAnamorphicStreak: clamped,
    );
    updateRecipe(updated);
  }

  /// Sets the anamorphic streak coating tint profile.
  void setFlareAnamorphicTint(FlareAnamorphicTint tint) {
    final updated = _currentState.activeRecipe.copyWith(
      flareStreakTint: tint.toRust(),
    );
    updateRecipe(updated);
  }

  /// Sets the iris ghost reflections and starburst intensity (`[0.0, 1.0]`).
  void setIrisGhosts(double value) {
    final clamped = value.clamp(0.0, 1.0);
    final updated = _currentState.activeRecipe.copyWith(
      flareGhostIntensity: clamped,
    );
    updateRecipe(updated);
  }

  /// Sets the Cauchy spectral dispersion / chromatic aberration amount (`[0.0, 1.0]`).
  void setSpectralDispersion(double value) {
    final clamped = value.clamp(0.0, 1.0);
    final updated = _currentState.activeRecipe.copyWith(
      spectralDispersionAmount: clamped,
    );
    updateRecipe(updated);
  }

  /// Sets the physical aperture blade count (`Circular`, `5`, `6`, `7`, `8`, `9`).
  void setApertureBladeCount(ApertureBladeCount count) {
    final updated = _currentState.activeRecipe.copyWith(
      apertureBlades: count.toRust(),
    );
    updateRecipe(updated);
  }

  /// Sets the anamorphic desqueeze factor for viewfinder preview and post-processing.
  void setAnamorphicDesqueeze(AnamorphicDesqueezeFactor desqueeze) {
    final updated = _currentState.activeRecipe.copyWith(
      desqueezeRatio: desqueeze.toRust(),
    );
    updateRecipe(updated);
  }

  /// Cycles to the next available [AnamorphicDesqueezeFactor].
  void cycleAnamorphicDesqueeze() {
    setAnamorphicDesqueeze(
      _nextEnumValue(
        AnamorphicDesqueezeFactor.values,
        _currentState.activeRecipe.typedDesqueezeRatio,
      ),
    );
  }

  /// Sets the cinematic aspect ratio framing mask crop.
  void setFramingAspectRatio(FramingAspectRatio ratio) {
    final updated = _currentState.activeRecipe.copyWith(
      framingMask: ratio.toRust(),
      framingMaskMode: FramingMaskOpacity.solid100.toRust(),
    );
    updateRecipe(updated);
  }

  /// Cycles to the next available [FramingAspectRatio].
  void cycleFramingAspectRatio() {
    setFramingAspectRatio(
      _nextEnumValue(
        FramingAspectRatio.values,
        _currentState.activeRecipe.typedFramingMask,
      ),
    );
  }

  /// Sets the matte shading opacity for out-of-frame framing areas.
  void setFramingMaskOpacity(FramingMaskOpacity opacity) {
    final updated = _currentState.activeRecipe.copyWith(
      framingMaskMode: opacity.toRust(),
    );
    updateRecipe(updated);
  }

  /// Cycles to the next available [FramingMaskOpacity].
  void cycleFramingMaskOpacity() {
    setFramingMaskOpacity(
      _nextEnumValue(
        FramingMaskOpacity.values,
        _currentState.activeRecipe.typedFramingMaskMode,
      ),
    );
  }

  /// Sets the Brown-Conrady higher-order radial lens distortion coefficient $k_2$ (`[-1.0, 1.0]`).
  void setLensDistortionK2(double value) {
    final clamped = value.clamp(-1.0, 1.0);
    final updated = _currentState.activeRecipe.copyWith(
      lensDistortionK2: clamped,
    );
    updateRecipe(updated);
  }

  /// Sets the infrared & false-color emulsion filtration mode.
  void setInfraredMode(InfraredMode mode, {double? intensity}) {
    var updated = _currentState.activeRecipe.withInfraredMode(mode);
    if (intensity != null) {
      updated = updated.withInfraredIntensity(intensity.clamp(0.0, 1.0));
    }
    updateRecipe(updated);
  }

  /// Cycles to the next available [InfraredMode].
  void cycleInfraredMode() {
    setInfraredMode(
      _nextEnumValue(
        InfraredMode.values,
        _currentState.activeRecipe.typedInfraredMode,
      ),
    );
  }

  /// Toggles the precision digital horizon level indicator in the viewfinder.
  void toggleHorizonLevelIndicator() {
    _userModifiedLevelBeforeRestore = true;
    _setState(
      _currentState.copyWith(
        showLevelIndicator: !_currentState.showLevelIndicator,
      ),
    );
    _persistActiveCameraSession();
  }

  /// Toggles the Before/After split-curtain viewfinder comparison.
  void toggleSplitCompare() {
    final nextEnabled = !_currentState.splitCompareEnabled;
    _setState(_currentState.copyWith(splitCompareEnabled: nextEnabled));
    if (nextEnabled) {
      if (_currentState.filmLabGradesSelectedPhoto) {
        final editClip = _currentState.selectedVideoClip;
        if (editClip != null && editClip.is10BitLog) {
          _refreshViewfinder();
          return;
        }
      }
      final frame = _currentState.liveFrame;
      if (frame == null ||
          frame.gradedBmpBytes.isEmpty ||
          frame.ungradedBmpBytes.isEmpty ||
          identical(frame.ungradedBmpBytes, frame.gradedBmpBytes)) {
        _refreshViewfinder();
      }
    }
  }

  /// Adjusts the Before/After split-curtain position (`[0.05, 0.95]`).
  void setSplitCompareRatio(double ratio) {
    _setState(
      _currentState.copyWith(
        splitCompareRatio: ratio.clamp(
          AppConstants.minSplitCompareRatio,
          AppConstants.maxSplitCompareRatio,
        ),
      ),
    );
  }

  /// Toggles the False Color IRE zone diagnostic overlay.
  ///
  /// Enabling False Color clears conflicting `gamutWarningSpace` and
  /// `channelIsolationMode` overlays so HUD pills match the rendered frame.
  void toggleFalseColor() {
    final nextEnabled = !_currentState.activeRecipe.falseColorEnabled;
    updateRecipe(
      _currentState.activeRecipe.copyWith(
        falseColorEnabled: nextEnabled,
        gamutWarningSpace: nextEnabled ? GamutWarningSpace.off : null,
        channelIsolationMode: nextEnabled ? ChannelIsolationMode.off : null,
      ),
    );
  }

  /// Toggles the Highlight Clipping Zebra Stripes diagnostic overlay.
  void toggleZebraStripes() {
    updateRecipe(
      _currentState.activeRecipe.copyWith(
        zebraStripesEnabled: !_currentState.activeRecipe.zebraStripesEnabled,
      ),
    );
  }

  /// Sets the bidirectional midtone clarity (`[-1.0, 1.0]`, negative softens, positive boosts).
  void setClarity(double clarity) => updateRecipe(
    _currentState.activeRecipe.copyWith(clarity: clarity.clamp(-1.0, 1.0)),
  );

  /// Sets the opponent YCbCr chroma impulse & color noise reduction (`[0.0, 1.0]`).
  void setDenoiseChroma(double amount) => updateRecipe(
    _currentState.activeRecipe.copyWith(denoiseChroma: amount.clamp(0.0, 1.0)),
  );

  /// Sets the edge-preserving NLM luminance noise reduction (`[0.0, 1.0]`).
  void setDenoiseLuma(double amount) => updateRecipe(
    _currentState.activeRecipe.copyWith(denoiseLuma: amount.clamp(0.0, 1.0)),
  );

  /// Toggles or updates Sobel Focus Peaking sensitivity (`[0.0, 1.0]`).
  void setFocusPeakingSensitivity(double sensitivity) {
    final clamped = sensitivity.clamp(0.0, 1.0);
    final preLoupeBefore = _peakingSensitivityBeforeLoupe;
    if (preLoupeBefore != null) {
      _peakingSensitivityBeforeLoupe = clamped;
    }
    updateRecipe(
      _currentState.activeRecipe.copyWith(peakingSensitivity: clamped),
    );
    if (preLoupeBefore != null &&
        (preLoupeBefore - clamped).abs() >
            LayoutConstants.microFloatComparisonEpsilon) {
      _markStudioSettingsDirtyAndPersist(_currentState);
    }
  }

  /// Selects the Focus Peaking edge highlight color.
  void setFocusPeakingColor(FocusPeakingColor color) {
    updateRecipe(
      _currentState.activeRecipe.copyWith(peakingColor: color.toRust()),
    );
  }

  /// Cycles focus peaking mode: Off -> Green -> Blue -> Amber -> Off.
  void cycleFocusPeaking() {
    if (_currentState.activeRecipe.peakingSensitivity <=
        LayoutConstants.peakingDisabledSensitivity) {
      setFocusPeakingColor(FocusPeakingColor.green);
      setFocusPeakingSensitivity(_defaultCyclePeakingSensitivity);
      return;
    }
    const colors = FocusPeakingColor.values;
    final currentColorIndex = colors.indexOf(
      _currentState.activeRecipe.typedPeakingColor,
    );
    if (currentColorIndex >= 0 && currentColorIndex < colors.length - 1) {
      setFocusPeakingColor(colors[currentColorIndex + 1]);
    } else {
      setFocusPeakingSensitivity(LayoutConstants.peakingDisabledSensitivity);
    }
  }
}
