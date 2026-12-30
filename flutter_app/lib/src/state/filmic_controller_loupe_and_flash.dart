part of 'filmic_controller.dart';

/// Full-resolution 1:1 loupe ROI rendering, camera-shake threshold, and
/// hardware flash / AF-assist torch configuration for [FilmicStudioController].
extension FilmicStudioControllerLoupeAndFlashX on FilmicStudioController {
  /// Renders a true 1:1 full-resolution native pixel ROI crop around
  /// `(normX, normY)` for [capture] from its DNG negative or developed photo
  /// off the UI thread (`S67.1` / `S68.2`).
  Future<LoupeRoiCropResult?> renderCaptureOneToOneLoupeRoi({
    required CapturedFrameRecord capture,
    required double normX,
    required double normY,
    required int outWidth,
    required int outHeight,
    FilmRecipe? recipeOverride,
    FilmStockId? stockIdOverride,
    bool clearStockIdOverride = false,
  }) async {
    if (capture.isDeveloping || outWidth <= 0 || outHeight <= 0) {
      return null;
    }
    final clampedX = normX.isFinite ? normX.clamp(0.0, 1.0) : 0.5;
    final clampedY = normY.isFinite ? normY.clamp(0.0, 1.0) : 0.5;
    final targetRecipe = _sanitizeStillPhotoRecipe(
      recipeOverride ?? capture.recipeSnapshot,
    );
    final targetStockId = clearStockIdOverride
        ? null
        : (stockIdOverride ?? capture.stockPreset.id);
    final diskBaseline =
        (_currentState.filmLabGradesSelectedPhoto &&
            _photoRecordBeforeEdit?.id == capture.id)
        ? _photoRecordBeforeEdit!
        : capture;
    final lutOverrideActive =
        _currentState.filmLabGradesSelectedPhoto &&
        _photoRecordBeforeEdit?.id == capture.id &&
        _hasCustomLutChanged(
          _itemCustomLutBeforeEdit ?? CustomLutSessionSnapshot.none,
          _snapshotActiveCustomLut(),
        );
    final hasLiveLookOverride =
        capture.hasUnsavedEdits ||
        lutOverrideActive ||
        clearStockIdOverride ||
        targetStockId != diskBaseline.stockPreset.id ||
        targetRecipe !=
            _sanitizeStillPhotoRecipe(diskBaseline.recipeSnapshot) ||
        (capture.cropFactor - diskBaseline.cropFactor).abs() >
            LayoutConstants.fineFloatComparisonEpsilon ||
        capture.showFullNegative != diskBaseline.showFullNegative ||
        ((recipeOverride != null || stockIdOverride != null) &&
            _currentState.filmLabGradesSelectedPhoto &&
            _currentState.editHistory.canUndo);
    final isUncroppedOpenGate =
        capture.cropFactor <=
            LayoutConstants.unscaledCropFactor +
                LayoutConstants.fineFloatComparisonEpsilon &&
        targetRecipe.typedFramingMask == FramingAspectRatio.openGate;
    final preferDngRoi =
        capture.summary.hasNegative &&
        (hasLiveLookOverride ||
            capture.isRawOnly ||
            capture.showFullNegative ||
            isUncroppedOpenGate);
    if (preferDngRoi) {
      final rawBytes = await _loadRawNegativeForEdit(capture.id);
      if (rawBytes != null && rawBytes.isNotEmpty) {
        final (dngNormX, dngNormY) = _mapCroppedLoupeNormToSensorNorm(
          capture: capture,
          recipe: targetRecipe,
          normX: clampedX,
          normY: clampedY,
        );
        final effectiveRecipe = targetRecipe.copyWith(
          framingMask: FramingAspectRatio.openGate.toRust(),
        );
        try {
          return await _captureWorker.renderDngFullResRoiCropBmp(
            dngBytes: rawBytes,
            recipe: effectiveRecipe,
            stockId: targetStockId,
            normX: dngNormX,
            normY: dngNormY,
            outWidth: outWidth,
            outHeight: outHeight,
          );
        } on Object catch (err) {
          debugPrint(
            'FilmicStudioController: renderDngFullResRoiCropBmp(${capture.id}) failed: $err',
          );
        }
      }
    }
    if (!hasLiveLookOverride && !capture.isRawOnly) {
      try {
        final developedBytes = await loadDevelopedJpeg(capture.id);
        if (developedBytes.isNotEmpty) {
          return await _captureWorker.renderEncodedPhotoRoiCropBmp(
            encodedBytes: developedBytes,
            normX: clampedX,
            normY: clampedY,
            outWidth: outWidth,
            outHeight: outHeight,
          );
        }
      } on Object catch (err) {
        debugPrint(
          'FilmicStudioController: renderEncodedPhotoRoiCropBmp(${capture.id}) failed: $err',
        );
      }
    }
    if (hasLiveLookOverride) {
      final liveEncodedRoi = await _renderLiveGradedNonDngLoupeRoi(
        capture: capture,
        targetRecipe: targetRecipe,
        targetStockId: targetStockId,
        normX: clampedX,
        normY: clampedY,
        outWidth: outWidth,
        outHeight: outHeight,
      );
      if (liveEncodedRoi != null) {
        return liveEncodedRoi;
      }
    }
    if (!preferDngRoi && capture.summary.hasNegative) {
      final rawBytes = await _loadRawNegativeForEdit(capture.id);
      if (rawBytes != null && rawBytes.isNotEmpty) {
        try {
          return await _captureWorker.renderDngFullResRoiCropBmp(
            dngBytes: rawBytes,
            recipe: targetRecipe,
            stockId: targetStockId,
            normX: clampedX,
            normY: clampedY,
            outWidth: outWidth,
            outHeight: outHeight,
          );
        } on Object catch (err) {
          debugPrint(
            'FilmicStudioController: fallback renderDngFullResRoiCropBmp(${capture.id}) failed: $err',
          );
        }
      }
    }
    return null;
  }

  bool _evaluateCameraShakeWarning({
    required double shutterSeconds,
    required double equivalentFocalMm,
    required double gyroRadPerSec,
  }) {
    final safeFocal = equivalentFocalMm > 1.0
        ? equivalentFocalMm
        : defaultFallbackEquivalentFocalMm;
    final thresholdSeconds = 1.0 / (reciprocalFocalShakeMultiplier * safeFocal);
    return shutterSeconds > thresholdSeconds &&
        gyroRadPerSec > gyroShakeMotionThresholdRadPerSec;
  }

  /// Selects the hardware flash / continuous LED torch mode (`Off`, `Auto`, `On`, `Torch`).
  void setFlashMode(FlashMode mode) {
    if (mode == _currentState.flashMode) {
      return;
    }
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    _setState(_currentState.copyWith(flashMode: mode));
    syncHardwareFlashConfiguration();
  }

  /// Cycles through the flash modes supported by the active lens and capture mode.
  void cycleFlashMode() {
    final caps = _currentState.hardwareCapabilities;
    final next = _currentState.flashMode.nextAvailable(
      isVideoMode: _currentState.captureMode.isVideo,
      supportsFlash: caps.supportsFlash,
      supportsTorch: caps.supportsTorch,
      allowAllWhenSimulated:
          _currentState.feedSourceMode == CameraFeedSourceMode.calibrationBench,
    );
    setFlashMode(next);
  }

  /// Selects the optional 20% AF-assist helping light mode (`Off`, `20% Light`).
  void setAfAssistLightMode(AfAssistLightMode mode) {
    if (mode == _currentState.afAssistLightMode) {
      return;
    }
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    _setState(_currentState.copyWith(afAssistLightMode: mode));
    syncHardwareFlashConfiguration();
  }

  /// Toggles the optional 20% AF-assist helping light pulsed during discrete AF scans.
  void toggleAfAssistLight() =>
      setAfAssistLightMode(_currentState.afAssistLightMode.toggled);

  /// Pushes the active [FlashMode] and [AfAssistLightMode] (clamped via
  /// [FilmicStudioState.effectiveFlashMode] and
  /// [FilmicStudioState.effectiveAfAssistLightMode] for the active lens and
  /// capture mode while preserving user preferences across front/rear flips)
  /// to the live camera session.
  void syncHardwareFlashConfiguration() {
    if (_currentState.feedSourceMode !=
        CameraFeedSourceMode.webOrDeviceCamera) {
      return;
    }
    unawaited(
      _cameraService.setFlashConfiguration(
        flashMode: _currentState.effectiveFlashMode,
        afAssistLight: _currentState.effectiveAfAssistLightMode,
      ),
    );
  }
}
