part of 'filmic_controller.dart';

/// Extension on [FilmicStudioController] for Auto-Exposure guardrails
/// (`Max ISO`, `Min Shutter` / `1/f`, `Min ISO`, `Max Shutter`) and
/// Rust-backed Photo Frame rendering (`GalleryWhite`, `ObsidianMatte`,
/// `InstantCaption`, `FilmRebate35mm`).
extension FilmicStudioControllerExposureAndFramesX on FilmicStudioController {
  /// Updates the Auto-Exposure maximum ISO ceiling (`Off`, `400`..`6400`).
  void setMaxIsoPreset(MaxIsoPreset preset) {
    _updateAutoExposureGuardrails(
      _currentState.autoExposureGuardrails.copyWith(maxIso: preset),
    );
  }

  /// Updates the Auto-Exposure minimum ISO floor (`Off`, `50`..`400`).
  void setMinIsoPreset(MinIsoPreset preset) {
    _updateAutoExposureGuardrails(
      _currentState.autoExposureGuardrails.copyWith(minIso: preset),
    );
  }

  /// Updates the Auto-Exposure minimum shutter speed (`Off`, `1/f`, `1/30`..`1/1000`).
  void setMinShutterPreset(MinShutterPreset preset) {
    _updateAutoExposureGuardrails(
      _currentState.autoExposureGuardrails.copyWith(minShutter: preset),
    );
  }

  /// Updates the Auto-Exposure maximum shutter speed (`Off`, `1/1000`..`1/8000`).
  void setMaxShutterPreset(MaxShutterPreset preset) {
    _updateAutoExposureGuardrails(
      _currentState.autoExposureGuardrails.copyWith(maxShutter: preset),
    );
  }

  void _updateAutoExposureGuardrails(AutoExposureGuardrails nextGuardrails) {
    if (nextGuardrails == _currentState.autoExposureGuardrails) {
      return;
    }
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    _userModifiedCameraLookBeforeRestore = true;
    _resetDisplayedAutoExposureTimers();
    _setState(
      _currentState.copyWith(
        autoExposureGuardrails: nextGuardrails,
        clearDisplayedAutoExposure: true,
      ),
    );
    syncHardwareAutoExposureLimits();
    recomputeBoundedAutoExposure();
    _persistActiveCameraSession();
  }

  static const double _defaultReciprocalSafetyFactor = 1.0;

  bool _hasActiveAutoExposureLimits(AutoExposureLimits limits) =>
      limits.minIso > 0 ||
      limits.maxIso > 0 ||
      limits.minShutterSpeedS > 0.0 ||
      limits.maxShutterSpeedS > 0.0 ||
      limits.reciprocalFocalMinShutter;

  /// Resolves the effective Rust [AutoExposureLimits] by folding Shutter Priority
  /// (`Tv`) or ISO Priority (`ISO`) locks into [FilmicStudioState.autoExposureGuardrails].
  AutoExposureLimits _effectiveAutoExposureLimits() =>
      _bridge.resolveExposurePriorityLimits(
        mode: _currentState.exposureControlMode,
        lockedShutterS: _currentState.shutterSpeedS,
        lockedIso: _currentState.activeRecipe.iso,
        guardrails: _currentState.autoExposureGuardrails.toRustLimits(),
      );

  /// Pushes the active [AutoExposureGuardrails] and Exposure Priority locks (`Tv` / `ISO`)
  /// to the native camera session (`Camera2` / `AVFoundation` / Web AE) so the live
  /// viewfinder and video recordings obey all shutter and ISO limits in real time.
  void syncHardwareAutoExposureLimits() {
    final focalMm = _currentState.effectiveLensFocalMm;
    final effectiveLimits = _effectiveAutoExposureLimits();
    if (!_currentState.isAutoExposure ||
        !_hasActiveAutoExposureLimits(effectiveLimits)) {
      unawaited(
        _cameraService.setAutoExposureLimits(
          minExposureTimeNs: 0,
          maxExposureTimeNs: 0,
          minIso: 0,
          maxIso: 0,
          slowestShutterSeconds: 0.0,
          fastestShutterSeconds: 0.0,
          enforceReciprocalShutter: false,
          reciprocalSafetyFactor: _defaultReciprocalSafetyFactor,
          effectiveFocalLengthMm: focalMm,
        ),
      );
      return;
    }
    final fastestS = effectiveLimits.maxShutterSpeedS;
    final slowestS = effectiveLimits.reciprocalFocalMinShutter
        ? _currentState.autoExposureGuardrails.effectiveSlowestShutterS(focalMm)
        : effectiveLimits.minShutterSpeedS;
    final minExpNs = fastestS > 0.0
        ? (fastestS * nanosecondsPerSecond).round()
        : 0;
    final maxExpNs = slowestS > 0.0
        ? (slowestS * nanosecondsPerSecond).round()
        : 0;
    unawaited(
      _cameraService.setAutoExposureLimits(
        minExposureTimeNs: minExpNs,
        maxExposureTimeNs: maxExpNs,
        minIso: effectiveLimits.minIso,
        maxIso: effectiveLimits.maxIso,
        slowestShutterSeconds: slowestS,
        fastestShutterSeconds: fastestS,
        enforceReciprocalShutter: effectiveLimits.reciprocalFocalMinShutter,
        reciprocalSafetyFactor: _defaultReciprocalSafetyFactor,
        effectiveFocalLengthMm: focalMm,
      ),
    );
  }

  /// Re-evaluates Auto-Exposure (`shutterSpeedS`, `activeRecipe.iso`, and
  /// `isAutoExposureBounded`) when `isAutoExposure` is active.
  void recomputeBoundedAutoExposure() {
    if (!_currentState.isAutoExposure) {
      _clearAutoExposureBoundedFlags();
      return;
    }
    final effectiveLimits = _effectiveAutoExposureLimits();
    final hasLimits = _hasActiveAutoExposureLimits(effectiveLimits);
    if (_currentState.feedSourceMode == CameraFeedSourceMode.calibrationBench) {
      if (!hasLimits) {
        _clearAutoExposureBoundedFlags();
        return;
      }
      final bounded = _bridge.meteredBenchAutoExposure(
        scene: _currentState.scenePreset,
        exposureBiasEv: _currentState.activeRecipe.exposureCompensation,
        focalLengthMm: _currentState.effectiveLensFocalMm,
        limits: effectiveLimits,
      );
      _applyBoundedExposureSolution(bounded);
      _refreshViewfinder();
      return;
    }
    final lastFrame = _lastLiveCameraFrame;
    if (lastFrame != null &&
        ((lastFrame.sensorExposureTimeNs ?? 0) > 0 ||
            (lastFrame.sensorIso ?? 0) > 0)) {
      final expNs =
          lastFrame.sensorExposureTimeNs ??
          (_currentState.shutterSpeedS * nanosecondsPerSecond).round();
      final iso = lastFrame.sensorIso ?? _currentState.activeRecipe.iso;
      _applyBoundedExposureSolution(
        _solveSensorBoundedExposure(
          meteredShutterS: expNs / nanosecondsPerSecond,
          meteredIso: iso,
          limits: effectiveLimits,
        ),
      );
    } else if (hasLimits) {
      _applyBoundedExposureSolution(
        _solveSensorBoundedExposure(
          meteredShutterS: _currentState.shutterSpeedS,
          meteredIso: _currentState.activeRecipe.iso,
          limits: effectiveLimits,
        ),
      );
    } else {
      _clearAutoExposureBoundedFlags();
    }
  }

  void _clearAutoExposureBoundedFlags() {
    if (_currentState.isAutoExposureBounded ||
        _currentState.isAutoExposureShutterBounded ||
        _currentState.isAutoExposureIsoBounded) {
      _setState(
        _currentState.copyWith(
          isAutoExposureBounded: false,
          isAutoExposureShutterBounded: false,
          isAutoExposureIsoBounded: false,
        ),
      );
    }
  }

  BoundedExposureResult _solveSensorBoundedExposure({
    required double meteredShutterS,
    required int meteredIso,
    required AutoExposureLimits limits,
  }) {
    final caps = _currentState.hardwareCapabilities;
    final expRange = caps.exposureTimeRangeNs;
    final isoRange = caps.isoRange;
    return _bridge.solveBoundedAutoExposure(
      meteredShutterS: meteredShutterS,
      meteredIso: meteredIso,
      focalLengthMm: _currentState.effectiveLensFocalMm,
      sensorMinShutterS: expRange.isSupported
          ? expRange.minNs / nanosecondsPerSecond
          : _minMeteredShutterSeconds,
      sensorMaxShutterS: expRange.isSupported
          ? expRange.maxNs / nanosecondsPerSecond
          : _maxMeteredShutterSeconds,
      sensorMinIso: isoRange.effectiveMinIso,
      sensorMaxIso: isoRange.effectiveMaxIso,
      limits: limits,
    );
  }

  void _applyBoundedExposureSolution(BoundedExposureResult bounded) {
    final sanitized = _bridge.sanitize(
      _currentState.activeRecipe.copyWith(
        exposureTimeNs: bounded.exposureTimeNs,
        iso: bounded.iso,
      ),
    );
    final shakeWarning = _evaluateCameraShakeWarning(
      shutterSeconds: bounded.shutterSpeedS,
      equivalentFocalMm: _currentState.effectiveLensFocalMm,
      gyroRadPerSec: _currentState.gyroMotionMagnitude,
    );
    int? snappedDisplayIso;
    double? snappedDisplayShutterS;
    final isLiveCamera =
        _currentState.feedSourceMode == CameraFeedSourceMode.webOrDeviceCamera;
    if (isLiveCamera && _currentState.isAutoExposure) {
      final stabilized = _bridge.stabilizeAutoExposureReadout(
        rawIso: bounded.iso,
        rawShutterS: bounded.shutterSpeedS,
        prevDisplayIso: 0,
        prevDisplayShutterS: 0.0,
        elapsedSinceIsoChangeMs: 0,
        elapsedSinceShutterChangeMs: 0,
        limits: _effectiveAutoExposureLimits(),
        focalLengthMm: _currentState.effectiveLensFocalMm,
      );
      snappedDisplayIso = stabilized.displayIso;
      snappedDisplayShutterS = stabilized.displayShutterS;
      final now = _clockNow();
      _lastDisplayAutoIsoChangedAt = now;
      _lastDisplayAutoShutterChangedAt = now;
    }
    final syncedEditDoc = _resolveUpdatedEditDocument(sanitized);
    _setState(
      _currentState.copyWith(
        shutterSpeedS: bounded.shutterSpeedS,
        activeRecipe: sanitized,
        activeEditDocument: syncedEditDoc.document,
        clearActiveEditDocument: syncedEditDoc.clear,
        isAutoExposureBounded: bounded.clampedIso || bounded.clampedShutter,
        isAutoExposureShutterBounded: bounded.clampedShutter,
        isAutoExposureIsoBounded: bounded.clampedIso,
        displayedAutoIso: snappedDisplayIso,
        displayedAutoShutterSpeedS: snappedDisplayShutterS,
        clearDisplayedAutoExposure: !isLiveCamera,
        focusExposureHud: _currentState.focusExposureHud.copyWith(
          cameraShakeWarning: shakeWarning,
        ),
      ),
    );
  }

  CapturedFrameRecord? get _activeScopedFrameCapture {
    final s = _currentState;
    final inPhotoScope =
        s.activeWorkspace == WorkspaceTab.darkroom ||
        s.filmLabGradesSelectedPhoto;
    if (!inPhotoScope || s.selectedVideoClip != null) {
      return null;
    }
    final selected = s.selectedCapture;
    if (selected == null || selected.isDeveloping) {
      return null;
    }
    return selected;
  }

  /// Resolves the global camera/default [PhotoFrameConfig] taking
  /// [FilmRollSession.printWithBorders] into account (ignoring per-photo overrides).
  PhotoFrameConfig get globalCameraPhotoFrameConfig {
    final config = _currentState.photoFrameConfig;
    if (config.isEnabled) {
      return config;
    }
    if (_currentState.filmRollSession.printWithBorders) {
      return config.copyWith(preset: PhotoFramePreset.filmRebate35mm);
    }
    return config;
  }

  /// Resolves the isolated [PhotoFrameConfig] for a specific [record],
  /// preferring [CapturedFrameRecord.frameConfigOverride] when set and
  /// falling back to [globalCameraPhotoFrameConfig].
  PhotoFrameConfig frameConfigForCapture(CapturedFrameRecord? record) =>
      record?.frameConfigOverride ?? globalCameraPhotoFrameConfig;

  /// Resolves the effective [PhotoFrameConfig] for the active surface:
  /// returns [frameConfigForCapture] for the selected photo in Darkroom or
  /// Film Lab photo-edit mode, and [globalCameraPhotoFrameConfig] elsewhere.
  PhotoFrameConfig get effectivePhotoFrameConfig {
    final scopedPhoto = _activeScopedFrameCapture;
    if (scopedPhoto != null) {
      return frameConfigForCapture(scopedPhoto);
    }
    return globalCameraPhotoFrameConfig;
  }

  /// Alias for [setPhotoFramePreset] used by Darkroom frame selector callers.
  void selectPhotoFramePreset(PhotoFramePreset preset) =>
      setPhotoFramePreset(preset);

  /// Selects the active [PhotoFramePreset]: isolates to the selected photo's
  /// [CapturedFrameRecord.frameConfigOverride] when inspecting/editing a photo
  /// in Darkroom or Film Lab, or updates the global camera default otherwise.
  void setPhotoFramePreset(PhotoFramePreset preset) {
    if (_activeScopedFrameCapture != null) {
      setSelectedPhotoFramePreset(preset);
      return;
    }
    setGlobalPhotoFramePreset(preset);
  }

  /// Updates the global camera/default [PhotoFramePreset] and keeps
  /// [FilmRollSession.printWithBorders] synchronized without mutating explicit
  /// per-photo [CapturedFrameRecord.frameConfigOverride] records.
  void setGlobalPhotoFramePreset(PhotoFramePreset preset) {
    final currentConfig = _currentState.photoFrameConfig;
    final currentPrintBorders = _currentState.filmRollSession.printWithBorders;
    final enabled = preset != PhotoFramePreset.off;
    if (currentConfig.preset == preset && currentPrintBorders == enabled) {
      return;
    }
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    final nextConfig = currentConfig.copyWith(
      preset: preset,
      lastActivePreset: preset == PhotoFramePreset.off
          ? currentConfig.lastActivePreset
          : preset,
    );
    final nextRollSession = _currentState.filmRollSession.copyWith(
      printWithBorders: enabled,
    );
    _clearFramedPreviewCache();
    _setState(
      _currentState.copyWith(
        photoFrameConfig: nextConfig,
        filmRollSession: nextRollSession,
      ),
    );
    _syncPrintFrameModifierFromConfig(nextConfig);
    _persistActiveCameraSession();
    unawaited(_rollStore.persistRollSession(nextRollSession));
  }

  /// Updates ONLY the selected photo's [CapturedFrameRecord.frameConfigOverride]
  /// preset without mutating the global camera border setting or sibling photos.
  void setSelectedPhotoFramePreset(PhotoFramePreset preset) {
    final selected = _currentState.selectedCapture;
    if (selected == null || selected.isDeveloping) {
      return;
    }
    final currentConfig = frameConfigForCapture(selected);
    if (currentConfig.preset == preset) {
      return;
    }
    final nextConfig = currentConfig.copyWith(
      preset: preset,
      lastActivePreset: preset == PhotoFramePreset.off
          ? currentConfig.lastActivePreset
          : preset,
    );
    setSelectedPhotoFrameConfig(
      nextConfig,
      recordQuickUndo: _currentState.activeWorkspace == WorkspaceTab.darkroom,
    );
  }

  /// Applies an explicit per-photo [PhotoFrameConfig] override onto the
  /// currently selected photo in [FilmicStudioState.capturedRoll].
  void setSelectedPhotoFrameConfig(
    PhotoFrameConfig nextConfig, {
    bool recordQuickUndo = false,
    bool requireActiveFrameForDirty = false,
  }) => _commitSelectedPhotoFrameOverride(
    nextConfig,
    recordQuickUndo: recordQuickUndo,
    requireActiveFrameForDirty: requireActiveFrameForDirty,
  );

  void _applyFrameImprintToggle(
    PhotoFrameConfig Function(PhotoFrameConfig base) transform,
  ) {
    final scoped = _activeScopedFrameCapture;
    if (scoped != null) {
      setSelectedPhotoFrameConfig(
        transform(frameConfigForCapture(scoped)),
        requireActiveFrameForDirty: true,
      );
      return;
    }
    _updateGlobalPhotoFrameConfig(transform(_currentState.photoFrameConfig));
  }

  /// Toggles whether the Film Simulation name is imprinted on photo frames.
  void setPhotoFrameShowFilmSimulation(bool show) =>
      _applyFrameImprintToggle((c) => c.copyWith(showFilmSimulation: show));

  /// Toggles whether optical & exposure EXIF specs are imprinted on frames.
  void setPhotoFrameShowExposureMetadata(bool show) =>
      _applyFrameImprintToggle((c) => c.copyWith(showExposureMetadata: show));

  /// Toggles whether roll/frame or capture date labels are imprinted on frames.
  void setPhotoFrameShowCaptionLabel(bool show) =>
      _applyFrameImprintToggle((c) => c.copyWith(showCaptionLabel: show));

  void _updateGlobalPhotoFrameConfig(PhotoFrameConfig nextConfig) {
    if (nextConfig == _currentState.photoFrameConfig) {
      return;
    }
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    _clearFramedPreviewCache();
    _setState(_currentState.copyWith(photoFrameConfig: nextConfig));
    _syncPrintFrameModifierFromConfig(nextConfig);
    _persistActiveCameraSession();
  }

  void _clearFramedPreviewCache() {
    final prevBytes = _cachedFramedPreviewBytes;
    _framedPreviewEpoch += 1;
    _inFlightFramedPreviewKeyByController[this] = null;
    _cachedFramedPreviewKey = null;
    _cachedFramedPreviewBytes = null;
    if (prevBytes != null) {
      GaplessBmpImage.evict(prevBytes);
    }
  }

  static final Expando<int> _inFlightFramedPreviewKeyByController =
      Expando<int>('inFlightFramedPreviewKey');

  static Uint8List Function() _buildFramedPreviewTask(
    Uint8List rawPreview,
    PhotoFrameSpec spec,
  ) =>
      () => const FilmicBridgeService().renderFramedPreviewBmp(
        previewBytes: rawPreview,
        spec: spec,
      );

  /// Returns memoized Rust-rendered framed preview BMP bytes for [record] in Darkroom,
  /// or `record.summary.previewBmpBytes` when framing is disabled.
  Uint8List resolveDarkroomDisplayPreviewBytes(CapturedFrameRecord record) {
    final rawPreview = record.summary.previewBmpBytes;
    final frameConfig = frameConfigForCapture(record);
    if (!frameConfig.isEnabled || rawPreview.isEmpty || record.isDeveloping) {
      if (_inFlightFramedPreviewKeyByController[this] != null) {
        _framedPreviewEpoch += 1;
        _inFlightFramedPreviewKeyByController[this] = null;
      }
      return rawPreview;
    }
    final spec = frameConfig.buildSpecForCapture(
      record,
      defaultRollNumber: _currentState.filmRollSession.rollNumber,
    );
    final cacheKey = Object.hash(
      record.id,
      identityHashCode(rawPreview),
      rawPreview.length,
      record.recipeSnapshot,
      record.stockPreset.id,
      spec,
    );
    if (_cachedFramedPreviewKey == cacheKey &&
        _cachedFramedPreviewBytes != null) {
      return _cachedFramedPreviewBytes!;
    }
    if (isNativeRustOffloadSynchronous ||
        _captureWorker.runsSynchronouslyInTests) {
      try {
        final rendered = _bridge.renderFramedPreviewBmp(
          previewBytes: rawPreview,
          spec: spec,
        );
        final prevBytes = _cachedFramedPreviewBytes;
        _framedPreviewEpoch += 1;
        _inFlightFramedPreviewKeyByController[this] = null;
        _cachedFramedPreviewKey = cacheKey;
        _cachedFramedPreviewBytes = rendered;
        if (prevBytes != null &&
            !identical(prevBytes, rendered) &&
            !identical(prevBytes, rawPreview)) {
          GaplessBmpImage.evict(prevBytes);
        }
        unawaited(GaplessBmpImage.prewarmCache(rendered));
        return rendered;
      } on Object catch (err) {
        debugPrint(
          '[FilmicController] renderFramedPreviewBmp fallback for ${record.id}: $err',
        );
        return rawPreview;
      }
    }
    if (_inFlightFramedPreviewKeyByController[this] != cacheKey) {
      final session = _session;
      if (session == null) {
        return rawPreview;
      }
      final epoch = ++_framedPreviewEpoch;
      _inFlightFramedPreviewKeyByController[this] = cacheKey;
      final recordId = record.id;
      unawaited(
        runNativeRustOffload(_buildFramedPreviewTask(rawPreview, spec))
            .then((rendered) {
              if (!identical(_session, session) ||
                  epoch != _framedPreviewEpoch ||
                  _inFlightFramedPreviewKeyByController[this] != cacheKey) {
                return;
              }
              final selected = _currentState.selectedCapture;
              if (selected != null && selected.id != recordId) {
                _inFlightFramedPreviewKeyByController[this] = null;
                return;
              }
              _inFlightFramedPreviewKeyByController[this] = null;
              final prevBytes = _cachedFramedPreviewBytes;
              _cachedFramedPreviewKey = cacheKey;
              _cachedFramedPreviewBytes = rendered;
              if (prevBytes != null &&
                  !identical(prevBytes, rendered) &&
                  !identical(prevBytes, rawPreview)) {
                GaplessBmpImage.evict(prevBytes);
              }
              unawaited(GaplessBmpImage.prewarmCache(rendered));
              _setState(
                _currentState.copyWith(
                  framedPreviewRevision:
                      _currentState.framedPreviewRevision + 1,
                ),
              );
            })
            .catchError((Object err) {
              if (identical(_session, session) &&
                  epoch == _framedPreviewEpoch &&
                  _inFlightFramedPreviewKeyByController[this] == cacheKey) {
                _inFlightFramedPreviewKeyByController[this] = null;
              }
              debugPrint(
                '[FilmicController] async renderFramedPreviewBmp fallback for $recordId: $err',
              );
            }),
      );
    }
    return rawPreview;
  }

  /// Updates the instantaneous gyro angular velocity (`rad/s`) via Rust
  /// [FilmicBridgeSsotX.stepImuOrientationFilter], recomputes
  /// `cameraShakeWarning`, and integrates horizontal yaw/pan angle to auto-release
  /// pinned tap-AF reticles when the camera pans (`S5`, `AF-02`).
  void updateGyroMotion(double radPerSec) {
    final now = _clockNow();
    final prevGyroAt = _lastGyroSampleAt;
    _lastGyroSampleAt = now;
    final dtSecForImu = prevGyroAt != null
        ? (now.difference(prevGyroAt).inMicroseconds / 1e6).clamp(0.0, 0.25)
        : 0.0;
    final lastGrav = _lastGravityReading;
    _imuOrientationState = _bridge.stepImuOrientationFilter(
      prev: _imuOrientationState,
      sample: ImuSampleInput(
        accelX: lastGrav?.x ?? 0.0,
        accelY: lastGrav?.y ?? 0.0,
        accelZ: lastGrav?.z ?? 0.0,
        gyroXRadS: 0.0,
        gyroYRadS: 0.0,
        gyroZRadS: radPerSec.isFinite ? radPerSec : 0.0,
        dtSeconds: dtSecForImu,
        complementaryAlpha: AppConstants.defaultImuComplementaryAlpha,
      ),
    );
    final magnitude = _imuOrientationState.gyroMotionMagnitudeRadS;
    final shakeWarning = _evaluateCameraShakeWarning(
      shutterSeconds: _currentState.shutterSpeedS,
      equivalentFocalMm: _currentState.effectiveLensFocalMm,
      gyroRadPerSec: magnitude,
    );
    final hud = _currentState.focusExposureHud;
    var shouldReleaseTapAfOnPan = false;
    if (_currentState.isAutoFocus &&
        !hud.aeAfLocked &&
        hud.focusReticleNormalized != null) {
      final lockedAt = _afLockedAt;
      if (lockedAt != null &&
          now.difference(lockedAt).inMilliseconds >=
              LayoutConstants.afPanReleaseGracePeriodMs) {
        const gyroMicrosPerSecond = 1e6;
        const gyroPanMinDtSec = 0.016;
        const gyroPanMaxDtSec = 0.25;
        const gyroPanDefaultDtSec = 0.10;
        const gyroPanMaxDecayDtSec = 10.0;
        const gyroPanDecayTimeConstantSec = 1.2;
        const gyroPanZeroSnapDeg = 0.05;
        const gyroPanAccumulateThresholdRadS = 0.08;
        if (magnitude > gyroPanAccumulateThresholdRadS) {
          final dtSec = prevGyroAt != null
              ? (now.difference(prevGyroAt).inMicroseconds /
                        gyroMicrosPerSecond)
                    .clamp(gyroPanMinDtSec, gyroPanMaxDtSec)
              : gyroPanDefaultDtSec;
          _accumulatedGyroPanAngleDeg +=
              magnitude * dtSec * LayoutConstants.radiansToDegrees;
          if (_accumulatedGyroPanAngleDeg >=
              LayoutConstants.afPanReleaseAngleDeg) {
            shouldReleaseTapAfOnPan = true;
          }
        } else if (_accumulatedGyroPanAngleDeg > 0.0) {
          final decayDtSec = prevGyroAt != null
              ? (now.difference(prevGyroAt).inMicroseconds /
                        gyroMicrosPerSecond)
                    .clamp(0.0, gyroPanMaxDecayDtSec)
              : gyroPanDefaultDtSec;
          final decayed =
              _accumulatedGyroPanAngleDeg *
              math.exp(-decayDtSec / gyroPanDecayTimeConstantSec);
          _accumulatedGyroPanAngleDeg = decayed < gyroPanZeroSnapDeg
              ? 0.0
              : decayed;
        }
      }
    } else {
      _accumulatedGyroPanAngleDeg = 0.0;
    }

    const gyroEmitEpsilonRadS = 0.015;
    final shakeChanged = hud.cameraShakeWarning != shakeWarning;
    final magnitudeChanged =
        (magnitude - _currentState.gyroMotionMagnitude).abs() >=
        gyroEmitEpsilonRadS;
    if (shakeChanged || magnitudeChanged) {
      _setState(
        _currentState.copyWith(
          gyroMotionMagnitude: magnitude,
          focusExposureHud: shakeChanged
              ? _currentState.focusExposureHud.copyWith(
                  cameraShakeWarning: shakeWarning,
                )
              : null,
        ),
      );
    }
    if (shouldReleaseTapAfOnPan) {
      _clearAfLockTrackingState();
      unawaited(clearTapFocusReticle());
    }
  }

  /// Toggles the Darkroom 1:1 100% inspection loupe at [normalizedPosition] on press-and-hold (`S5`).
  void setDarkroomOneToOneLoupe({
    required bool active,
    Offset? normalizedPosition,
  }) {
    final effectivePos =
        normalizedPosition ??
        const Offset(
          LayoutConstants.verticalCenterRatio,
          LayoutConstants.verticalCenterRatio,
        );
    final clampedPos = _clampNormalizedOffset(effectivePos);
    _setState(
      _currentState.copyWith(
        focusExposureHud: _currentState.focusExposureHud.copyWith(
          darkroomOneToOneLoupeActive: active,
          darkroomLoupeNormalized: clampedPos,
        ),
      ),
    );
  }

  /// Returns `true` when [capture] has uncommitted look, stock, push/pull, LUT,
  /// border, or crop edits relative to its persisted on-disk render in Film Lab.
  bool hasUncommittedFilmLabEdits(CapturedFrameRecord capture) {
    if (capture.hasUnsavedEdits) {
      return true;
    }
    final cur = _currentState;
    if (!cur.filmLabGradesSelectedPhoto) {
      return false;
    }
    final activeStillRecipe = _sanitizeStillPhotoRecipe(cur.activeRecipe);
    final captureStillRecipe = _sanitizeStillPhotoRecipe(
      capture.recipeSnapshot,
    );
    final baselineLut =
        _itemCustomLutBeforeEdit ?? CustomLutSessionSnapshot.none;
    final lutChanged = _hasCustomLutChanged(
      baselineLut,
      _snapshotActiveCustomLut(),
    );
    if (lutChanged ||
        cur.editHistory.canUndo ||
        activeStillRecipe != captureStillRecipe ||
        cur.activeStockId != capture.stockPreset.id) {
      return true;
    }
    final baseline = _photoRecordBeforeEdit;
    if (baseline != null && baseline.id == capture.id) {
      return cur.activeStockId != baseline.stockPreset.id ||
          cur.activePushPullStop != baseline.pushPullStop ||
          activeStillRecipe !=
              _sanitizeStillPhotoRecipe(baseline.recipeSnapshot) ||
          capture.frameConfigOverride != baseline.frameConfigOverride ||
          (capture.cropFactor - baseline.cropFactor).abs() >
              LayoutConstants.fineFloatComparisonEpsilon ||
          capture.showFullNegative != baseline.showFullNegative;
    }
    return false;
  }

  (double, double) _mapCroppedLoupeNormToSensorNorm({
    required CapturedFrameRecord capture,
    required FilmRecipe recipe,
    required double normX,
    required double normY,
  }) {
    if (capture.showFullNegative) {
      return (normX, normY);
    }
    final crop = math.max(
      LayoutConstants.unscaledCropFactor,
      capture.cropFactor,
    );
    final targetAspect = recipe.typedFramingMask.targetAspect;
    var widthFraction = 1.0;
    var heightFraction = 1.0;
    if (targetAspect > 0.0) {
      final rawMeta = capture.rawMetadata;
      final sensorAr =
          (rawMeta != null && rawMeta.width > 0 && rawMeta.height > 0)
          ? rawMeta.width / rawMeta.height
          : (capture.summary.height > 0
                ? capture.summary.width / capture.summary.height
                : targetAspect);
      if (sensorAr > 0.0) {
        if (targetAspect < sensorAr) {
          widthFraction = (targetAspect / sensorAr).clamp(0.0, 1.0);
        } else if (targetAspect > sensorAr) {
          heightFraction = (sensorAr / targetAspect).clamp(0.0, 1.0);
        }
      }
    }
    final spanX = widthFraction / crop;
    final spanY = heightFraction / crop;
    return (
      (0.5 + (normX - 0.5) * spanX).clamp(0.0, 1.0),
      (0.5 + (normY - 0.5) * spanY).clamp(0.0, 1.0),
    );
  }

  Future<LoupeRoiCropResult?> _renderLiveGradedNonDngLoupeRoi({
    required CapturedFrameRecord capture,
    required FilmRecipe targetRecipe,
    required FilmStockId? targetStockId,
    required double normX,
    required double normY,
    required int outWidth,
    required int outHeight,
  }) async {
    final effectiveRecipe = capture.showFullNegative
        ? targetRecipe.copyWith(
            framingMask: FramingAspectRatio.openGate.toRust(),
          )
        : targetRecipe;
    final effectiveCrop = capture.showFullNegative
        ? LayoutConstants.unscaledCropFactor
        : capture.cropFactor;
    final ownerId = capture.effectiveRawOwnerId;
    try {
      final originalJpeg =
          await _rollStore.readOriginalJpeg(ownerId) ??
          (ownerId != capture.id
              ? await _rollStore.readOriginalJpeg(capture.id)
              : null);
      if (originalJpeg != null && originalJpeg.isNotEmpty) {
        final developed = await _captureWorker.developEncodedPhotoCropped(
          encodedBytes: originalJpeg,
          recipe: effectiveRecipe,
          stockId: targetStockId,
          cropFactor: effectiveCrop,
          jpegQuality: defaultQueuedJpegQuality,
        );
        if (developed.jpegBytes.isNotEmpty) {
          return await _captureWorker.renderEncodedPhotoRoiCropBmp(
            encodedBytes: developed.jpegBytes,
            normX: normX,
            normY: normY,
            outWidth: outWidth,
            outHeight: outHeight,
          );
        }
      }
      final ungradedBytes = await _loadUngradedPreviewForEdit(
        capture,
        capture.id,
      );
      if (ungradedBytes.isNotEmpty) {
        final originalCrop = _photoRecordBeforeEdit?.id == capture.id
            ? _photoRecordBeforeEdit!.cropFactor
            : capture.cropFactor;
        final relativeCrop = originalCrop > 0.0
            ? (effectiveCrop / originalCrop).clamp(
                LayoutConstants.unscaledCropFactor,
                LayoutConstants.maxEditCropFactor,
              )
            : LayoutConstants.unscaledCropFactor;
        final developed = await _captureWorker.developEncodedPhotoCropped(
          encodedBytes: ungradedBytes,
          recipe: effectiveRecipe,
          stockId: targetStockId,
          cropFactor: relativeCrop,
          jpegQuality: defaultQueuedJpegQuality,
        );
        if (developed.jpegBytes.isNotEmpty) {
          return await _captureWorker.renderEncodedPhotoRoiCropBmp(
            encodedBytes: developed.jpegBytes,
            normX: normX,
            normY: normY,
            outWidth: outWidth,
            outHeight: outHeight,
          );
        }
      }
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: live non-DNG loupe ROI render(${capture.id}) failed: $err',
      );
    }
    return null;
  }
}
