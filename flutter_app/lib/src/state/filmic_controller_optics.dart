part of 'filmic_controller.dart';

const double _focusLockSummaryProcessingTimeMs = 0.1;
const double _horizonRollStateEpsilon = 0.15;
const double _plumbNormStateEpsilon = 0.012;
const double _millisecondsPerSecond = 1000.0;

T _nextEnumValue<T extends Enum>(List<T> values, T current) =>
    values[(current.index + 1) % values.length];

/// S2 Output Resolution, S3 Real Lens Routing & Framing View Mode,
/// S4 Gravity Orientation & Horizon Roll, and S8 Tactile Focus/Haptics
/// extension methods for [FilmicStudioController].
extension FilmicStudioControllerOpticsX on FilmicStudioController {
  /// Selects the JPEG output resolution cap (`Native`, `24 MP`, `16 MP`, `12 MP`) (S2).
  void setOutputResolution(OutputResolution resolution) {
    _setState(
      _currentState.copyWith(
        outputResolution: resolution,
        maxResolutionCaptureEnabled: false,
      ),
    );
  }

  /// Enables or disables optional maximum sensor resolution capture (e.g., 48MP / 50MP / 200MP
  /// unbinned `MAXIMUM_RESOLUTION` stream when supported by the active lens).
  void setMaxResolutionCaptureEnabled(bool enabled) {
    _setState(
      _currentState.copyWith(
        outputResolution: enabled
            ? OutputResolution.native
            : _currentState.outputResolution,
        maxResolutionCaptureEnabled: enabled,
      ),
    );
  }

  /// Sets the viewfinder framing preview mode (`cropView` vs `frameLines`) (S3).
  void setFramingViewMode(FramingViewMode mode) {
    _setState(_currentState.copyWith(framingViewMode: mode));
    unawaited(_applyActiveViewfinderZoom(immediate: true));
    _refreshViewfinder();
  }

  /// Toggles the viewfinder between [FramingViewMode.cropView] and
  /// [FramingViewMode.frameLines] (S3).
  void toggleFramingViewMode() {
    final nextMode = _currentState.framingViewMode == FramingViewMode.cropView
        ? FramingViewMode.frameLines
        : FramingViewMode.cropView;
    setFramingViewMode(nextMode);
  }

  /// Sets the tablet / wide-screen shutter placement (`Right`, `Left`, `Bottom`).
  void setTabletShutterPlacement(TabletShutterPlacement placement) {
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    _setState(_currentState.copyWith(tabletShutterPlacement: placement));
  }

  /// Two-finger pinch zoom is always continuous; legacy callers requesting
  /// stepped stops normalize cleanly to [PinchZoomMode.continuous].
  void setPinchZoomMode(PinchZoomMode mode) {
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    _isPinchGestureActive = false;
    _pinchStartFocalMm = null;
    _setState(
      _currentState.copyWith(
        pinchZoomMode: PinchZoomMode.continuous,
        focusExposureHud: _currentState.focusExposureHud.copyWith(
          isPinchZooming: false,
        ),
      ),
    );
    unawaited(_rollStore.persistPinchZoomMode(PinchZoomMode.continuous));
  }

  /// Toggles the viewfinder and capture framing gate between Full Sensor
  /// ([FramingAspectRatio.openGate]) and Center Square `1:1`
  /// ([FramingAspectRatio.ratio1x1]), while keeping stored RAW/DNG negatives
  /// at the full sensor resolution.
  void toggleSquareFramingMode() {
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    final currentRatio = _currentState.activeRecipe.typedFramingMask;
    final nextRatio = currentRatio == FramingAspectRatio.ratio1x1
        ? FramingAspectRatio.openGate
        : FramingAspectRatio.ratio1x1;
    _setState(
      _currentState.copyWith(framingViewMode: FramingViewMode.cropView),
    );
    updateRecipe(
      _currentState.activeRecipe.copyWith(
        framingMask: nextRatio.toRust(),
        framingMaskMode: FramingMaskOpacity.solid100.toRust(),
      ),
    );
  }

  /// Updates the physical camera inventory the device focal stops are planned from (S3).
  /// The current focal is kept; it snaps to the nearest stop the new cameras offer.
  void setAvailablePhysicalCameras(List<PhysicalCamera> cameras) {
    _setState(
      _currentState.copyWith(
        availablePhysicalCameras: List<PhysicalCamera>.unmodifiable(cameras),
      ),
    );
  }

  /// Toggles the Darkroom "Full Negative" view on the currently selected
  /// [CapturedFrameRecord] so the photographer can inspect or re-develop the
  /// uncropped sensor negative (S3).
  Future<void> toggleSelectedCaptureFullNegative() {
    final current = _currentState.selectedCapture;
    if (current == null ||
        (!current.summary.hasNegative && !current.showFullNegative)) {
      return SynchronousFuture<void>(null);
    }
    final updatedRecord = current.copyWith(
      showFullNegative: !current.showFullNegative,
      hasUnsavedEdits: current.isSavedToLibrary
          ? true
          : current.hasUnsavedEdits,
    );
    _replaceRollRecord(updatedRecord);
    if (_currentState.filmLabGradesSelectedPhoto) {
      _scheduleInteractivePhotoPreviewGrade();
      return SynchronousFuture<void>(null);
    }
    if (updatedRecord.summary.hasNegative &&
        (updatedRecord.cropFactor >
                LayoutConstants.unscaledCropFactor +
                    LayoutConstants.fineFloatComparisonEpsilon ||
            updatedRecord.recipeSnapshot.typedFramingMask !=
                FramingAspectRatio.openGate)) {
      return redevelopSelectedCapture();
    }
    return _rollStore.updateFrameSaveMetadata(updatedRecord);
  }

  /// Non-destructively adjusts the center crop / zoom factor (`1.0×..8.0×`) in
  /// Film Lab (re-framing from the full-sensor RAW negative with Undo/Redo
  /// tracking) or routes the live camera / Calibration Bench viewfinder zoom.
  void setFramingCropFactor(double cropFactor) {
    if (!cropFactor.isFinite) {
      return;
    }
    final clamped = cropFactor.clamp(
      LayoutConstants.minEditCropFactor,
      LayoutConstants.maxEditCropFactor,
    );
    if (_currentState.filmLabGradesSelectedPhoto &&
        _currentState.selectedVideoClip == null) {
      final current = _currentState.selectedCapture;
      if (current == null) {
        return;
      }
      if ((current.cropFactor - clamped).abs() <=
              LayoutConstants.microFloatComparisonEpsilon &&
          !current.showFullNegative) {
        return;
      }
      final idx = _currentState.capturedRoll.indexWhere(
        (r) => r.id == current.id,
      );
      if (idx < 0) {
        return;
      }
      final prevCrop = current.cropFactor > 0.0
          ? current.cropFactor
          : LayoutConstants.unscaledCropFactor;
      final baseFocalMm = current.lensFocalMm > 0.0
          ? current.lensFocalMm / prevCrop
          : current.lensFocalMm;
      final seededBase = _currentState.editHistory.entries.isEmpty
          ? EditHistoryState.seeded(
              recipe: _currentState.activeRecipe,
              stockId: _currentState.activeStockId,
              pushPullStop: _currentState.activePushPullStop,
              cropFactor: current.cropFactor,
              stockName: _stockNameForId(
                _currentState.activeStockId,
                _currentState.filmStockCatalog,
              ),
            )
          : _currentState.editHistory;
      final nextHistory = seededBase.push(
        recipe: _currentState.activeRecipe,
        stockId: _currentState.activeStockId,
        pushPullStop: _currentState.activePushPullStop,
        cropFactor: clamped,
        label:
            '${StringConstants.opticsCropStopsLabel} ${clamped.toStringAsFixed(2)}×',
        scrubSessionId: currentDialScrubSessionId,
      );
      final updatedRoll =
          List<CapturedFrameRecord>.of(_currentState.capturedRoll)
            ..[idx] = current.copyWith(
              cropFactor: clamped,
              lensFocalMm: baseFocalMm * clamped,
              showFullNegative: false,
            );
      _setState(
        _currentState.copyWith(
          capturedRoll: updatedRoll,
          editHistory: nextHistory,
        ),
      );
      _scheduleInteractivePhotoPreviewGrade();
      return;
    }
    unawaited(updateCameraControlZoom(clamped));
  }

  /// Resets both crop magnification (`1.0×`) and aspect-ratio framing gate
  /// ([FramingAspectRatio.openGate]) to the uncropped full sensor.
  void resetFramingToFullSensor() {
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    if (_currentState.filmLabGradesSelectedPhoto &&
        _currentState.selectedVideoClip == null) {
      final current = _currentState.selectedCapture;
      if (current != null) {
        final idx = _currentState.capturedRoll.indexWhere(
          (r) => r.id == current.id,
        );
        if (idx >= 0) {
          final prevCrop = current.cropFactor > 0.0
              ? current.cropFactor
              : LayoutConstants.unscaledCropFactor;
          final baseFocalMm = current.lensFocalMm > 0.0
              ? current.lensFocalMm / prevCrop
              : current.lensFocalMm;
          final seededHistory = _currentState.editHistory.entries.isEmpty
              ? EditHistoryState.seeded(
                  recipe: _currentState.activeRecipe,
                  stockId: _currentState.activeStockId,
                  pushPullStop: _currentState.activePushPullStop,
                  cropFactor: current.cropFactor,
                  stockName: _stockNameForId(
                    _currentState.activeStockId,
                    _currentState.filmStockCatalog,
                  ),
                )
              : _currentState.editHistory;
          final updatedRoll =
              List<CapturedFrameRecord>.of(_currentState.capturedRoll)
                ..[idx] = current.copyWith(
                  cropFactor: LayoutConstants.unscaledCropFactor,
                  lensFocalMm: baseFocalMm,
                  showFullNegative: false,
                );
          _setState(
            _currentState.copyWith(
              capturedRoll: updatedRoll,
              editHistory: seededHistory,
            ),
          );
        }
      }
      updateRecipe(
        _currentState.activeRecipe.copyWith(
          framingMask: FramingAspectRatio.openGate.toRust(),
        ),
        historyLabel: StringConstants.opticsResetFullSensorLabel,
      );
      return;
    }
    updateRecipe(
      _currentState.activeRecipe.copyWith(
        framingMask: FramingAspectRatio.openGate.toRust(),
      ),
      historyLabel: StringConstants.opticsResetFullSensorLabel,
    );
    if (!_currentState.filmLabGradesSelectedPhoto) {
      unawaited(updateCameraControlZoom(LayoutConstants.unscaledCropFactor));
    }
  }

  /// Updates the live OS display surface rotation (`0`, `90`, `180`, `270` CCW)
  /// independently of gravity samples (e.g. stationary foldable unfold/rotate).
  void updateDisplayRotationDegrees(int displayRotationDegrees) {
    final normalized = normalizeDisplayRotationDegrees(displayRotationDegrees);
    if (normalized == _currentState.displayRotationDegrees) {
      return;
    }
    _setState(_currentState.copyWith(displayRotationDegrees: normalized));
  }

  /// Evaluates device [CaptureOrientation], continuous horizon roll, and 2D overhead
  /// plumb spirit-level state in Rust (`evaluate_horizon_level`), applying micro-tremor
  /// EMA smoothing on raw accelerometer streams, level-lock tactile detents, and
  /// 900 ms settled auto-dimming (S4).
  void updateGravity(GravityVector gravity, {int? displayRotationDegrees}) {
    final nextDisplayRotation = displayRotationDegrees != null
        ? normalizeDisplayRotationDegrees(displayRotationDegrees)
        : _currentState.displayRotationDegrees;
    final displayRotationChanged =
        nextDisplayRotation != _currentState.displayRotationDegrees;
    final now = _clockNow();
    final filtered = gravity.source == GravitySource.accelerometer
        ? _smoothAccelerometerGravity(gravity, now)
        : _passThroughGravity(gravity);
    _lastGravityReading = filtered;
    final prevLevel = _currentState.horizonLevel;
    final nextLevel = evaluateHorizonLevel(
      gravity: filtered,
      previous: prevLevel,
    );
    if (_currentState.activeWorkspace != WorkspaceTab.viewfinder) {
      _horizonSettleTimer?.cancel();
      _horizonSettleTimer = null;
      if (nextLevel.orientation != _currentState.captureOrientation ||
          displayRotationChanged) {
        _setState(
          _currentState.copyWith(
            captureOrientation: nextLevel.orientation,
            displayRotationDegrees: nextDisplayRotation,
            horizonRollDegrees: nextLevel.rollDegrees,
            horizonLevel: nextLevel,
            isHorizonLevelSettled: false,
          ),
        );
      }
      return;
    }
    _evaluateAfPanReleaseOnGravity(filtered, now);
    if (!_currentState.showLevelIndicator) {
      _horizonSettleTimer?.cancel();
      _horizonSettleTimer = null;
      if (nextLevel.orientation != _currentState.captureOrientation ||
          displayRotationChanged) {
        _setState(
          _currentState.copyWith(
            captureOrientation: nextLevel.orientation,
            displayRotationDegrees: nextDisplayRotation,
            horizonRollDegrees: nextLevel.rollDegrees,
            horizonLevel: nextLevel,
            isHorizonLevelSettled: false,
          ),
        );
      }
      return;
    }
    final isActiveLevelMode =
        nextLevel.mode == HorizonLevelMode.horizon ||
        nextLevel.mode == HorizonLevelMode.plumb;
    _maybeTriggerHorizonLevelDetent(
      prevLevel: prevLevel,
      nextLevel: nextLevel,
      isActiveLevelMode: isActiveLevelMode,
      now: now,
    );
    final nextSettled = _updateHorizonSettleTimer(
      nextLevel: nextLevel,
      isActiveLevelMode: isActiveLevelMode,
    );
    final changed =
        nextLevel.orientation != _currentState.captureOrientation ||
        displayRotationChanged ||
        nextLevel.mode != prevLevel.mode ||
        nextLevel.isLevel != prevLevel.isLevel ||
        nextSettled != _currentState.isHorizonLevelSettled ||
        (nextLevel.rollDegrees - _currentState.horizonRollDegrees).abs() >=
            _horizonRollStateEpsilon ||
        (nextLevel.plumbXNorm - prevLevel.plumbXNorm).abs() >=
            _plumbNormStateEpsilon ||
        (nextLevel.plumbYNorm - prevLevel.plumbYNorm).abs() >=
            _plumbNormStateEpsilon;
    if (!changed) {
      return;
    }
    _setState(
      _currentState.copyWith(
        captureOrientation: nextLevel.orientation,
        displayRotationDegrees: nextDisplayRotation,
        horizonRollDegrees: nextLevel.rollDegrees,
        horizonLevel: nextLevel,
        isHorizonLevelSettled: nextSettled,
      ),
    );
  }

  GravityVector _passThroughGravity(GravityVector gravity) {
    _lastAccelSample = null;
    _lastAccelSampleAt = null;
    _imuOrientationState =
        FilmicStudioController._uninitializedImuOrientationState;
    return gravity;
  }

  GravityVector _smoothAccelerometerGravity(
    GravityVector sample,
    DateTime now,
  ) {
    if (!sample.x.isFinite || !sample.y.isFinite || !sample.z.isFinite) {
      return sample;
    }
    final curMag = math.sqrt(
      sample.x * sample.x + sample.y * sample.y + sample.z * sample.z,
    );
    if (curMag < LayoutConstants.accelMinMagnitudeG) {
      _lastAccelSample = sample;
      _lastAccelSampleAt = now;
      return sample;
    }
    final prevAt = _lastAccelSampleAt;
    final dtMs = prevAt != null ? now.difference(prevAt).inMilliseconds : 0;
    final validDtSec = (dtMs > 0 && dtMs <= LayoutConstants.accelSmoothMaxDtMs)
        ? dtMs / _millisecondsPerSecond
        : 0.0;
    final prevState = (validDtSec > 0.0 && _imuOrientationState.initialized)
        ? _imuOrientationState
        : FilmicStudioController._uninitializedImuOrientationState;
    final nextImu = _bridge.stepImuOrientationFilter(
      prev: prevState,
      sample: ImuSampleInput(
        accelX: sample.x,
        accelY: sample.y,
        accelZ: sample.z,
        gyroXRadS: 0.0,
        gyroYRadS: 0.0,
        gyroZRadS: 0.0,
        dtSeconds: validDtSec,
        complementaryAlpha: AppConstants.defaultImuComplementaryAlpha,
      ),
    );
    _imuOrientationState = nextImu;
    final smoothed = GravityVector(
      x: nextImu.filteredGravityX,
      y: nextImu.filteredGravityY,
      z: nextImu.filteredGravityZ,
      source: GravitySource.accelerometer,
    );
    _lastAccelSample = smoothed;
    _lastAccelSampleAt = now;
    return smoothed;
  }

  void _maybeTriggerHorizonLevelDetent({
    required HorizonLevelState prevLevel,
    required HorizonLevelState nextLevel,
    required bool isActiveLevelMode,
    required DateTime now,
  }) {
    if (!nextLevel.isLevel ||
        prevLevel.isLevel ||
        !isActiveLevelMode ||
        !_currentState.showLevelIndicator ||
        _currentState.activeWorkspace != WorkspaceTab.viewfinder) {
      return;
    }
    final lastDetent = _lastHorizonDetentAt;
    if (lastDetent != null &&
        now.difference(lastDetent) <
            const Duration(
              milliseconds: LayoutConstants.horizonDetentCooldownMs,
            )) {
      return;
    }
    _lastHorizonDetentAt = now;
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
  }

  bool _updateHorizonSettleTimer({
    required HorizonLevelState nextLevel,
    required bool isActiveLevelMode,
  }) {
    if (!nextLevel.isLevel || !isActiveLevelMode) {
      _horizonSettleTimer?.cancel();
      _horizonSettleTimer = null;
      return false;
    }
    if (_currentState.isHorizonLevelSettled) {
      return true;
    }
    _horizonSettleTimer ??= Timer(
      const Duration(milliseconds: LayoutConstants.horizonSettleDurationMs),
      () {
        _horizonSettleTimer = null;
        if (_session == null) {
          return;
        }
        final cur = _currentState;
        if (cur.activeWorkspace != WorkspaceTab.viewfinder) {
          return;
        }
        final stillActiveLevel =
            cur.horizonLevel.isLevel &&
            (cur.horizonLevel.mode == HorizonLevelMode.horizon ||
                cur.horizonLevel.mode == HorizonLevelMode.plumb);
        if (stillActiveLevel && !cur.isHorizonLevelSettled) {
          _setState(cur.copyWith(isHorizonLevelSettled: true));
        }
      },
    );
    return false;
  }

  void _cancelHorizonTrackingTimers() {
    _horizonSettleTimer?.cancel();
    _horizonSettleTimer = null;
    _lastAccelSample = null;
    _lastAccelSampleAt = null;
    _imuOrientationState =
        FilmicStudioController._uninitializedImuOrientationState;
    _lastGravityReading = null;
  }

  void _resetHorizonLevelState() {
    _cancelHorizonTrackingTimers();
    if (_currentState.horizonLevel != HorizonLevelState.initial ||
        _currentState.isHorizonLevelSettled) {
      _setState(
        _currentState.copyWith(
          horizonLevel: HorizonLevelState.initial,
          horizonRollDegrees: 0.0,
          isHorizonLevelSettled: false,
        ),
      );
    }
  }

  /// Refreshes the live preview / synthetic viewfinder frame immediately.
  void refreshLivePreview() {
    _refreshViewfinder();
  }
}
