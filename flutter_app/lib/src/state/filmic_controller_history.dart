part of 'filmic_controller.dart';

/// Undo / Redo edit history stack & momentary A/B original hold for
/// [FilmicStudioController].
extension FilmicControllerEditHistory on FilmicStudioController {
  String _stockNameForId(FilmStockId stockId, List<FilmStockPreset> catalog) {
    for (final preset in catalog) {
      if (preset.id == stockId) {
        return preset.name;
      }
    }
    return stockId.name;
  }

  EditHistoryState _recordRecipeHistory({
    required FilmRecipe previousRecipe,
    required FilmRecipe nextRecipe,
    required FilmStockId nextStockId,
    FilmPushPullStop? nextPushPullStop,
    double? nextCropFactor,
    String? explicitLabel,
  }) {
    final effectiveStop = nextPushPullStop ?? _currentState.activePushPullStop;
    final effectiveCrop = nextCropFactor ?? _activeHistoryCropFactor;
    final seededBase = _currentState.editHistory.entries.isEmpty
        ? EditHistoryState.seeded(
            recipe: previousRecipe,
            stockId: _currentState.activeStockId,
            pushPullStop: _currentState.activePushPullStop,
            cropFactor: _activeHistoryCropFactor,
            stockName: _stockNameForId(
              _currentState.activeStockId,
              _currentState.filmStockCatalog,
            ),
          )
        : _currentState.editHistory;
    if (explicitLabel == null &&
        nextStockId == _currentState.activeStockId &&
        effectiveStop == _currentState.activePushPullStop &&
        (effectiveCrop - _activeHistoryCropFactor).abs() <=
            LayoutConstants.fineFloatComparisonEpsilon &&
        isMonitoringOnlyRecipeDelta(previousRecipe, nextRecipe)) {
      return seededBase;
    }
    final activeScrubId =
        explicitLabel == null ? currentDialScrubSessionId : null;
    final currentEntry = seededBase.currentEntry;
    final canReuseScrubLabel = activeScrubId != null &&
        currentEntry != null &&
        currentEntry.scrubSessionId == activeScrubId &&
        currentEntry.label.isNotEmpty;
    final label = canReuseScrubLabel
        ? currentEntry.label
        : describeRecipeEditDelta(
            previousRecipe,
            nextRecipe,
            explicitLabel: explicitLabel,
          );
    return seededBase.push(
      recipe: nextRecipe,
      stockId: nextStockId,
      pushPullStop: effectiveStop,
      cropFactor: effectiveCrop,
      label: label,
      scrubSessionId: activeScrubId,
    );
  }

  void _syncPushPullBaselineOnSliderUpdate(
    FilmRecipe previous,
    FilmRecipe sanitized,
  ) {
    final base = _recipeBeforePushPull;
    final stop = _currentState.activePushPullStop;
    if (base == null || stop == FilmPushPullStop.boxSpeed) {
      return;
    }
    const eps = 1e-4;
    bool changed(double a, double b) => (a - b).abs() > eps;
    if (!changed(
          previous.exposureCompensation,
          sanitized.exposureCompensation,
        ) &&
        !changed(previous.contrast, sanitized.contrast) &&
        !changed(previous.grainAmount, sanitized.grainAmount) &&
        !changed(previous.grainRoughness, sanitized.grainRoughness) &&
        !changed(previous.shadowLift, sanitized.shadowLift)) {
      return;
    }
    _recipeBeforePushPull = base.copyWith(
      exposureCompensation: changed(
        previous.exposureCompensation,
        sanitized.exposureCompensation,
      )
          ? sanitized.exposureCompensation - stop.exposureEvOffset
          : base.exposureCompensation,
      contrast: changed(previous.contrast, sanitized.contrast)
          ? sanitized.contrast - stop.contrastOffset
          : base.contrast,
      grainAmount: changed(previous.grainAmount, sanitized.grainAmount)
          ? sanitized.grainAmount - stop.grainAmountOffset
          : base.grainAmount,
      grainRoughness: changed(previous.grainRoughness, sanitized.grainRoughness)
          ? sanitized.grainRoughness - stop.grainRoughnessOffset
          : base.grainRoughness,
      shadowLift: changed(previous.shadowLift, sanitized.shadowLift)
          ? sanitized.shadowLift - stop.shadowLiftOffset
          : base.shadowLift,
    );
  }

  /// Applies a non-destructive darkroom Push / Pull development stop
  /// (`Pull −1`, `Normal`, `Push +1`, `Push +2`) in the Film Lab (`Tone`)
  /// with exact round-trip reversal and Undo/Redo history tracking.
  void selectPushPullStop(FilmPushPullStop stop) {
    final currentStop = _currentState.activePushPullStop;
    if (stop == currentStop) {
      return;
    }
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    final previousRecipe = _currentState.activeRecipe;
    final base = _recipeBeforePushPull ??
        _bridge.sanitize(
          currentStop.removeFromRecipe(previousRecipe),
        );
    _recipeBeforePushPull = stop == FilmPushPullStop.boxSpeed ? null : base;
    final unpushedCurrent = previousRecipe.copyWith(
      exposureCompensation: base.exposureCompensation,
      contrast: base.contrast,
      grainAmount: base.grainAmount,
      grainRoughness: base.grainRoughness,
      shadowLift: base.shadowLift,
    );
    final pushed = _bridge.applyFilmPushPullStops(
      recipe: unpushedCurrent,
      deltaStops: stop.evDelta,
    );
    final sanitized = _bridge.sanitize(pushed);
    final toneCurves = _bridge.evaluateToneCurves(sanitized);
    final nextHistory = _recordRecipeHistory(
      previousRecipe: previousRecipe,
      nextRecipe: sanitized,
      nextStockId: _currentState.activeStockId,
      nextPushPullStop: stop,
      explicitLabel: 'Process: ${stop.label}',
    );
    final isGradingPhoto = _currentState.filmLabGradesSelectedPhoto;
    final syncedEditDoc = _resolveUpdatedEditDocument(
      sanitized,
      forceImmediate: true,
    );
    _setState(
      _currentState.copyWith(
        activePushPullStop: stop,
        activeRecipe: sanitized,
        toneCurveSamples: toneCurves,
        editHistory: nextHistory,
        hasManualEvOverride: isGradingPhoto
            ? _currentState.hasManualEvOverride
            : FilmicStudioController._computeHasManualEvOverride(
                sanitized,
                stop,
              ),
        lastExportedDeepLink: _bridge.encodeDeepLink(sanitized),
        activeEditDocument: syncedEditDoc.document,
        clearActiveEditDocument: syncedEditDoc.clear,
      ),
    );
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

  void _syncLiveCameraExposureBiasFromRecipe({
    required FilmRecipe previousRecipe,
    required FilmRecipe nextRecipe,
  }) {
    if (_currentState.filmLabGradesSelectedPhoto) {
      return;
    }
    final clampedHudEv = nextRecipe.exposureCompensation.clamp(
      minHudExposureBiasEv,
      maxHudExposureBiasEv,
    );
    final evChanged = (nextRecipe.exposureCompensation -
                    previousRecipe.exposureCompensation)
                .abs() >
            LayoutConstants.fineFloatComparisonEpsilon ||
        (_currentState.focusExposureHud.exposureBiasEv - clampedHudEv).abs() >
            LayoutConstants.fineFloatComparisonEpsilon;
    if ((_currentState.focusExposureHud.exposureBiasEv - clampedHudEv).abs() >
        LayoutConstants.fineFloatComparisonEpsilon) {
      _setState(
        _currentState.copyWith(
          focusExposureHud: _currentState.focusExposureHud.copyWith(
            exposureBiasEv: clampedHudEv,
          ),
        ),
      );
    }
    if (evChanged) {
      recomputeBoundedAutoExposure();
      unawaited(
          _dispatchExposureBiasLatestWins(nextRecipe.exposureCompensation));
    }
  }

  void _syncLiveCameraWhiteBalanceLockFromRecipe({
    required FilmRecipe previousRecipe,
    required FilmRecipe nextRecipe,
  }) {
    if (_currentState.filmLabGradesSelectedPhoto ||
        previousRecipe.smartAwb == nextRecipe.smartAwb) {
      return;
    }
    _syncHardwareWhiteBalanceLock(locked: !nextRecipe.smartAwb);
  }

  void _syncHardwareWhiteBalanceLock({required bool locked}) {
    if (_currentState.feedSourceMode !=
        CameraFeedSourceMode.webOrDeviceCamera) {
      return;
    }
    if (!_currentState.isCameraConnected &&
        !_cameraService.isLiveCameraStreaming) {
      return;
    }
    unawaited(
      _cameraService.setWhiteBalanceLock(locked: locked).catchError((
        Object err,
        StackTrace st,
      ) {
        debugPrint(
          '[FilmicStudioController] setWhiteBalanceLock($locked) failed: $err\n$st',
        );
        return false;
      }),
    );
  }

  /// Steps backward one entry in the edit history stack.
  bool undoEdit() =>
      _currentState.editHistory.canUndo &&
      jumpToEditHistory(_currentState.editHistory.currentIndex - 1);

  /// Steps forward one entry in the edit history stack.
  bool redoEdit() =>
      _currentState.editHistory.canRedo &&
      jumpToEditHistory(_currentState.editHistory.currentIndex + 1);

  /// Jumps directly to [index] in the edit history stack.
  bool jumpToEditHistory(int index) {
    final entries = _currentState.editHistory.entries;
    if (index < 0 ||
        index >= entries.length ||
        index == _currentState.editHistory.currentIndex) {
      return false;
    }
    final nextHistory = _currentState.editHistory.withIndex(index);
    final entry = nextHistory.currentEntry;
    if (entry == null) {
      return false;
    }
    _applyHistoryEntry(entry, nextHistory);
    return true;
  }

  void _applyHistoryEntry(
    EditHistoryEntry entry,
    EditHistoryState nextHistory,
  ) {
    final previousRecipe = _currentState.activeRecipe;
    final sanitized = _bridge.sanitize(entry.recipe);
    final toneCurves = _bridge.evaluateToneCurves(sanitized);
    _recipeBeforePushPull = entry.pushPullStop == FilmPushPullStop.boxSpeed
        ? null
        : _bridge.sanitize(
            entry.pushPullStop.removeFromRecipe(sanitized),
          );
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    var updatedRoll = _currentState.capturedRoll;
    if (_currentState.filmLabGradesSelectedPhoto &&
        _currentState.selectedVideoClip == null) {
      final selected = _currentState.selectedCapture;
      if (selected != null) {
        final idx = updatedRoll.indexWhere((r) => r.id == selected.id);
        if (idx >= 0) {
          final currentRecord = updatedRoll[idx];
          final prevCrop = currentRecord.cropFactor > 0.0
              ? currentRecord.cropFactor
              : LayoutConstants.unscaledCropFactor;
          final baseFocalMm = currentRecord.lensFocalMm > 0.0
              ? currentRecord.lensFocalMm / prevCrop
              : currentRecord.lensFocalMm;
          updatedRoll = List<CapturedFrameRecord>.of(updatedRoll)
            ..[idx] = currentRecord.copyWith(
              cropFactor: entry.cropFactor,
              lensFocalMm: baseFocalMm * entry.cropFactor,
              showFullNegative: false,
            );
        }
      }
    }
    final isGradingPhoto = _currentState.filmLabGradesSelectedPhoto;
    final baselineForEntry = _bridge.presetForStock(entry.stockId).recipe;
    if (isGradingPhoto) {
      if (entry.stockId != _currentState.activeStockId) {
        _photoEditFilmSimBaselineRecipe = null;
      }
    } else if (entry.stockId != _currentState.activeStockId) {
      _activeFilmSimBaselineRecipe = baselineForEntry;
    }
    final syncedEditDoc = _resolveUpdatedEditDocument(
      sanitized,
      forceImmediate: true,
    );
    _setState(
      _currentState.copyWith(
        capturedRoll: updatedRoll,
        activeStockId: entry.stockId,
        activePushPullStop: entry.pushPullStop,
        activeRecipe: sanitized,
        monoContrastFilter: isGradingPhoto
            ? _currentState.monoContrastFilter
            : FilmicStudioController._glassFilterFromRust(
                sanitized.monoContrastFilter,
              ),
        toneCurveSamples: toneCurves,
        editHistory: nextHistory,
        hasManualEvOverride: isGradingPhoto
            ? _currentState.hasManualEvOverride
            : FilmicStudioController._computeHasManualEvOverride(
                sanitized,
                entry.pushPullStop,
              ),
        hasManualWbOverride: isGradingPhoto
            ? _currentState.hasManualWbOverride
            : FilmicStudioController._computeHasManualWbOverride(
                sanitized,
                activeFilmSimBaselineRecipe,
              ),
        lastExportedDeepLink: _bridge.encodeDeepLink(sanitized),
        activeEditDocument: syncedEditDoc.document,
        clearActiveEditDocument: syncedEditDoc.clear,
      ),
    );
    if (!_currentState.filmLabGradesSelectedPhoto) {
      _syncLiveCameraExposureBiasFromRecipe(
        previousRecipe: previousRecipe,
        nextRecipe: sanitized,
      );
      _syncLiveCameraWhiteBalanceLockFromRecipe(
        previousRecipe: previousRecipe,
        nextRecipe: sanitized,
      );
      _persistActiveCameraSession();
    }
    _refreshViewfinder();
  }

  /// Activates or releases momentary press-and-hold original (Before) preview.
  void setHoldingOriginalCompare(bool holding) {
    if (_currentState.holdingOriginalCompare == holding) {
      return;
    }
    _setState(_currentState.copyWith(holdingOriginalCompare: holding));
    if (holding) {
      if (_currentState.filmLabGradesSelectedPhoto) {
        final editClip = _currentState.selectedVideoClip;
        if (editClip != null && editClip.is10BitLog) {
          _refreshViewfinder();
          return;
        }
      }
      if (_currentState.liveFrame != null &&
          _currentState.liveFrame!.ungradedBmpBytes.isEmpty) {
        _refreshViewfinder();
      }
    }
  }

  void _syncErrorStatusResetTimer(CameraCaptureStatus status) {
    if (status is CaptureStatusFailed) {
      if (_armedErrorStatus == status &&
          (_errorStatusResetTimer?.isActive ?? false)) {
        return;
      }
      _armedErrorStatus = status;
      _errorStatusResetTimer?.cancel();
      _errorStatusResetTimer = Timer(
        const Duration(seconds: LayoutConstants.errorSnackBarDurationSeconds),
        () {
          _errorStatusResetTimer = null;
          _armedErrorStatus = null;
          if (_session == null) {
            return;
          }
          clearFailedCaptureStatus();
        },
      );
    } else {
      _disarmErrorStatusTimer();
    }
  }
}
