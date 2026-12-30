part of 'filmic_controller.dart';

double Function() _buildSpotMeterTask({
  required Uint8List rgbBytes,
  required int width,
  required int height,
  required double normX,
  required double normY,
  required double radiusNorm,
}) =>
    () => const FilmicBridgeService().computeSpotMeterExposureEv(
      rgbBytes: rgbBytes,
      width: width,
      height: height,
      normX: normX,
      normY: normY,
      radiusNorm: radiusNorm,
    );

/// Manual exposure (`SS`/`ISO`/`EV`), `AE·AF L` lock, Manual Focus (`MF`) 5×/10×
/// Focus Loupe, Zone Focusing hyperfocal snap, and bounded Auto-Exposure (`AE`)
/// toggle helpers for [FilmicStudioController].
extension FilmicStudioControllerManualExposureX on FilmicStudioController {
  /// Software Zone V (`18%` middle-grey) spot exposure metering for fixed cameras
  /// without hardware AF or AE regions (e.g. macOS / iOS browser webcams).
  ///
  /// Samples the ungraded live frame in Rust (`compute_spot_meter_exposure_ev`),
  /// applies the resulting `1/3`-stop EV compensation to the active recipe/WebGPU
  /// preview, and places the `AE` spot-meter reticle with EV bias readout.
  void _tapSoftwareSpotMeterAt({
    required Offset clampedOffset,
    required int tapEpoch,
  }) {
    final polled = _cameraService.isLiveCameraStreaming
        ? _cameraService.pollLiveCameraRgbFrame()
        : null;
    final liveCam =
        (polled != null && polled.rgbBytes.isNotEmpty && polled.width > 0)
        ? polled
        : _lastLiveCameraFrame;
    final liveFrame = _currentState.liveFrame;

    final Uint8List sourceBytes;
    final int sourceWidth;
    final int sourceHeight;
    final double sourceCropFactor;
    var sampledGradedFallback = false;
    final decodedLiveCam =
        (liveCam != null && liveCam.width > 0 && liveCam.height > 0)
        ? BmpRgbDecoder.extractRgb8Frame(
            liveCam.rgbBytes,
            width: liveCam.width,
            height: liveCam.height,
          )
        : null;
    final decodedUngraded =
        (decodedLiveCam == null &&
            liveFrame != null &&
            liveFrame.width > 0 &&
            liveFrame.height > 0)
        ? BmpRgbDecoder.extractRgb8Frame(
            liveFrame.ungradedBmpBytes,
            width: liveFrame.width,
            height: liveFrame.height,
          )
        : null;
    final decodedGraded =
        (decodedLiveCam == null &&
            decodedUngraded == null &&
            liveFrame != null &&
            liveFrame.width > 0 &&
            liveFrame.height > 0)
        ? BmpRgbDecoder.extractRgb8Frame(
            liveFrame.gradedBmpBytes,
            width: liveFrame.width,
            height: liveFrame.height,
          )
        : null;
    if (decodedLiveCam != null) {
      sourceBytes = decodedLiveCam.rgbBytes;
      sourceWidth = decodedLiveCam.width;
      sourceHeight = decodedLiveCam.height;
      sourceCropFactor = liveCam!.cropFactor;
    } else if (decodedUngraded != null) {
      sourceBytes = decodedUngraded.rgbBytes;
      sourceWidth = decodedUngraded.width;
      sourceHeight = decodedUngraded.height;
      sourceCropFactor = _currentState.liveFrameCropFactor;
    } else if (decodedGraded != null) {
      sourceBytes = decodedGraded.rgbBytes;
      sourceWidth = decodedGraded.width;
      sourceHeight = decodedGraded.height;
      sourceCropFactor = _currentState.liveFrameCropFactor;
      sampledGradedFallback = true;
    } else {
      debugPrint(
        '[FilmicStudioController] software spot-meter skipped: no live frame bytes available',
      );
      return;
    }

    final isFront =
        _currentState.hardwareCapabilities.lensFacing == CameraLensFacing.front;
    final unmirroredDx =
        FilmicStudioControllerAfAndManualExposureX._mirrorXForFrontRgb(
          clampedOffset.dx,
          isFront: isFront,
        );
    final activeCrop = _currentState.framingViewMode == FramingViewMode.cropView
        ? _currentState.effectiveViewfinderCropFactor.clamp(
            LayoutConstants.unscaledCropFactor,
            maxMeteringCropFactorClamp,
          )
        : LayoutConstants.unscaledCropFactor;
    final alreadyCropped = sourceCropFactor.clamp(
      LayoutConstants.unscaledCropFactor,
      maxMeteringCropFactorClamp,
    );
    final remainingCrop = (activeCrop / alreadyCropped).clamp(
      LayoutConstants.unscaledCropFactor,
      maxMeteringCropFactorClamp,
    );
    final sampleX =
        (LayoutConstants.verticalCenterRatio +
                (unmirroredDx - LayoutConstants.verticalCenterRatio) /
                    remainingCrop)
            .clamp(0.0, 1.0);
    final sampleY =
        (LayoutConstants.verticalCenterRatio +
                (clampedOffset.dy - LayoutConstants.verticalCenterRatio) /
                    remainingCrop)
            .clamp(0.0, 1.0);
    final sampleRadius = (AppConstants.spotMeterPatchRadiusNorm / remainingCrop)
        .clamp(
          AppConstants.spotMeterMinRadiusNorm,
          AppConstants.spotMeterPatchRadiusNorm,
        );

    if (!isNativeRustOffloadSynchronous &&
        !_captureWorker.runsSynchronouslyInTests) {
      unawaited(
        runNativeRustOffload(
              _buildSpotMeterTask(
                rgbBytes: sourceBytes,
                width: sourceWidth,
                height: sourceHeight,
                normX: sampleX,
                normY: sampleY,
                radiusNorm: sampleRadius,
              ),
            )
            .then<void>((deltaEv) {
              if (_session == null || tapEpoch != _focusTapEpoch) {
                return;
              }
              _commitSpotMeterDeltaEv(
                deltaEv: deltaEv,
                sampledGradedFallback: sampledGradedFallback,
                clampedOffset: clampedOffset,
                tapEpoch: tapEpoch,
              );
            })
            .catchError((Object err) {
              debugPrint(
                '[FilmicStudioController] async spot-meter failed: $err',
              );
            }),
      );
      return;
    }

    final deltaEv = _bridge.computeSpotMeterExposureEv(
      rgbBytes: sourceBytes,
      width: sourceWidth,
      height: sourceHeight,
      normX: sampleX,
      normY: sampleY,
      radiusNorm: sampleRadius,
    );
    _commitSpotMeterDeltaEv(
      deltaEv: deltaEv,
      sampledGradedFallback: sampledGradedFallback,
      clampedOffset: clampedOffset,
      tapEpoch: tapEpoch,
    );
  }

  void _commitSpotMeterDeltaEv({
    required double deltaEv,
    required bool sampledGradedFallback,
    required Offset clampedOffset,
    required int tapEpoch,
  }) {
    final recipe = _currentState.activeRecipe;
    final hwEvRange =
        _currentState.hardwareCapabilities.exposureCompensationRangeStops;
    final hwAppliesEv =
        _currentState.feedSourceMode != CameraFeedSourceMode.calibrationBench &&
        !_currentState.filmLabGradesSelectedPhoto &&
        _currentState.isAutoExposure &&
        (_currentState.liveCameraStatus is LiveCameraStreaming ||
            _currentState.hardwareCapabilities.hasCameraHardware) &&
        hwEvRange.isSupported;
    final alreadyBakedEv = sampledGradedFallback
        ? recipe.exposureCompensation
        : (hwAppliesEv
              ? recipe.exposureCompensation.clamp(
                  hwEvRange.minEv,
                  hwEvRange.maxEv,
                )
              : 0.0);
    final stockDefaultEv = recipe.defaultExposureEv.isFinite
        ? recipe.defaultExposureEv
        : 0.0;
    final pushPullEv = _currentState.filmLabGradesSelectedPhoto
        ? 0.0
        : _currentState.activePushPullStop.exposureEvOffset;
    final uncompensatedZoneV = alreadyBakedEv + deltaEv;
    final homeEv = stockDefaultEv + pushPullEv;
    final rawTargetEv = uncompensatedZoneV + homeEv;
    final quantizedEv =
        uncompensatedZoneV.abs() < LayoutConstants.fineFloatComparisonEpsilon
        ? homeEv
        : (rawTargetEv * evThirdStopDivisor).round() / evThirdStopDivisor;
    final clampedEv = _snapEvToFilmSimHomeIfClose(
      quantizedEv,
    ).clamp(minHudExposureBiasEv, maxHudExposureBiasEv);
    final targetEv =
        clampedEv.abs() < LayoutConstants.fineFloatComparisonEpsilon
        ? 0.0
        : clampedEv;
    _isSubjectTrackerLatched = false;
    _bridge.resetAfSubjectTracker();
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.evThird));
    setExposureCompensation(targetEv);
    _setState(
      _currentState.copyWith(
        focusExposureHud: _currentState.focusExposureHud.copyWith(
          focusReticleNormalized: clampedOffset,
          loupeCenterNormalized: clampedOffset,
          focusTapSequence: tapEpoch,
          afLocked: false,
          afFailed: false,
          aeAfLocked: false,
          spotMeterOnly: true,
          exposureBiasEv: targetEv,
          hardwareAfState: HardwareAfState.inactive,
          isMfDialActive: false,
          activeLoupe: FocusLoupeMagnification.off,
          clearHalFocusDistance: true,
          clearLastMappedSensorRegion: true,
          clearTrackedSubject: true,
          clearTrackingAnchor: true,
        ),
      ),
    );
  }

  static final Expando<_LatestManualFocusQueue> _manualFocusQueues =
      Expando<_LatestManualFocusQueue>('manualFocusQueue');
  static final Expando<_LatestManualExposureQueue> _manualExposureQueues =
      Expando<_LatestManualExposureQueue>('manualExposureQueue');

  void _clearPendingManualFocusQueue() {
    _manualFocusQueues[this]?.pendingDiopters = null;
  }

  void _clearPendingManualExposureQueue() {
    _manualExposureQueues[this]?.pending = null;
  }

  /// Coalesces rapid `setManualFocus` dial updates (latest-wins) so high-rate
  /// focus scrubbing never queues a backlog of platform channel calls.
  Future<void> _dispatchManualFocusLatestWins(double diopters) {
    final queue = _manualFocusQueues[this] ??= _LatestManualFocusQueue();
    queue.pendingDiopters = diopters;
    return queue.activeDrain ??= () async {
      try {
        while (queue.pendingDiopters != null) {
          final next = queue.pendingDiopters!;
          queue.pendingDiopters = null;
          await _cameraService.setManualFocus(focusDioptersOrNorm: next);
          if (_session == null) {
            break;
          }
          _refreshViewfinder();
        }
      } finally {
        queue.activeDrain = null;
      }
    }();
  }

  /// Coalesces rapid `setManualExposure` (`SS`/`ISO`) dial updates (latest-wins)
  /// so high-rate manual exposure scrubbing stays instant.
  Future<void> _dispatchManualExposureLatestWins({
    required int exposureTimeNs,
    required int iso,
  }) {
    final queue = _manualExposureQueues[this] ??= _LatestManualExposureQueue();
    queue.pending = (exposureTimeNs: exposureTimeNs, iso: iso);
    return queue.activeDrain ??= () async {
      try {
        while (queue.pending != null) {
          final next = queue.pending!;
          queue.pending = null;
          await _cameraService.setManualExposure(
            exposureTimeNs: next.exposureTimeNs,
            iso: next.iso,
          );
          if (_session == null) {
            break;
          }
          _refreshViewfinder();
        }
      } finally {
        queue.activeDrain = null;
      }
    }();
  }

  /// Coalesces rapid `setExposureBias` updates (latest-wins) so 120Hz EV drags
  /// never queue a backlog of serial `AVCaptureDevice.lockForConfiguration` calls.
  Future<void> _dispatchExposureBiasLatestWins(double ev) {
    _pendingExposureBiasEv = ev;
    return _activeExposureBiasDrain ??= _drainExposureBiasQueue();
  }

  Future<void> _drainExposureBiasQueue() async {
    try {
      while (_pendingExposureBiasEv != null) {
        final next = _pendingExposureBiasEv!;
        _pendingExposureBiasEv = null;
        await _cameraService.setExposureBias(next);
      }
    } finally {
      _activeExposureBiasDrain = null;
    }
  }

  /// Steps exposure compensation bias by `thirdStopDelta / 3.0` stops within `[-3.0, +3.0] EV`,
  /// triggers [HapticPattern.evThird], updates the active recipe, and drives the sensor (`S5`).
  Future<void> dragExposureBiasByThirdStops(int thirdStopDelta) async {
    if (thirdStopDelta == 0) {
      return;
    }
    final hwRange =
        _currentState.hardwareCapabilities.exposureCompensationRangeStops;
    final minEv = hwRange.minEv < 0.0
        ? math.max(minHudExposureBiasEv, hwRange.minEv)
        : minHudExposureBiasEv;
    final maxEv = hwRange.maxEv > 0.0
        ? math.min(maxHudExposureBiasEv, hwRange.maxEv)
        : maxHudExposureBiasEv;
    final currentEv = _currentState.activeRecipe.exposureCompensation.clamp(
      minEv,
      maxEv,
    );
    final rawNext = currentEv + (thirdStopDelta / evThirdStopDivisor);
    final roundedThirds =
        (rawNext * evThirdStopDivisor).round() / evThirdStopDivisor;
    final snappedEv = _snapEvToFilmSimHomeIfClose(roundedThirds);
    final nextEv = snappedEv.clamp(minEv, maxEv);
    if ((nextEv - currentEv).abs() <
            LayoutConstants.fineFloatComparisonEpsilon &&
        (_currentState.focusExposureHud.exposureBiasEv - nextEv).abs() <
            LayoutConstants.fineFloatComparisonEpsilon) {
      return;
    }
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.evThird));
    updateRecipe(
      _currentState.activeRecipe.copyWith(exposureCompensation: nextEv),
    );
    await (_activeExposureBiasDrain ?? _dispatchExposureBiasLatestWins(nextEv));
  }

  /// Toggles `AE·AF L` lock on long-press, focusing and metering at [atPoint] first
  /// when locking a new target so the lock binds to the chosen subject (`S5`, `AF-04`).
  Future<void> toggleAeAfLock({Offset? atPoint, Size? viewportSize}) async {
    if (!_currentState.canLockAeOrAf) {
      debugPrint(
        '[FilmicStudioController] toggleAeAfLock skipped: camera lacks AE/AF lock capability',
      );
      return;
    }
    _pendingLiveFrameSceneChanged = false;
    _pendingLiveFrameSceneChangeTapEpoch =
        FilmicStudioController._invalidFocusTapEpoch;
    if (viewportSize != null &&
        viewportSize.width > 0.0 &&
        viewportSize.height > 0.0) {
      _lastViewfinderViewportSize = viewportSize;
    }
    final nextLocked = !_currentState.focusExposureHud.aeAfLocked;
    _afTapContinuousTransitionTimer?.cancel();
    _afTapContinuousTransitionTimer = null;
    final reticle = atPoint != null
        ? _clampNormalizedOffset(atPoint)
        : (_currentState.focusExposureHud.focusReticleNormalized ??
              const Offset(0.5, 0.5));
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.afLock));
    final isCalibrationBench =
        _currentState.feedSourceMode == CameraFeedSourceMode.calibrationBench;
    final sensorDiopters = _lastLiveCameraFrame?.sensorFocusDistanceDiopters;
    final hasLiveHardwareDiopters =
        !isCalibrationBench && sensorDiopters != null && sensorDiopters >= 0.0;

    if (nextLocked && atPoint != null) {
      final region = _mapNormalizedPointToSensorRegion(
        reticle,
        viewportSize: viewportSize,
      );
      final isFront =
          _currentState.hardwareCapabilities.lensFacing ==
          CameraLensFacing.front;
      final unmirroredDx =
          FilmicStudioControllerAfAndManualExposureX._mirrorXForFrontRgb(
            reticle.dx,
            isFront: isFront,
          );
      final benchCrop =
          (_currentState.activeLensRoute?.cropFactor ??
                  LayoutConstants.unscaledCropFactor)
              .clamp(
                LayoutConstants.unscaledCropFactor,
                maxMeteringCropFactorClamp,
              );
      final benchScenePoint = Offset(
        (LayoutConstants.verticalCenterRatio +
                (unmirroredDx - LayoutConstants.verticalCenterRatio) /
                    benchCrop)
            .clamp(0.0, 1.0),
        (LayoutConstants.verticalCenterRatio +
                (reticle.dy - LayoutConstants.verticalCenterRatio) / benchCrop)
            .clamp(0.0, 1.0),
      );
      final nextFocusDistanceM = isCalibrationBench
          ? _sampleSyntheticSceneDepthMeters(benchScenePoint)
          : (hasLiveHardwareDiopters
                ? _currentState.focusDistanceM
                : _estimateLiveAnchorFocusDistanceMeters(reticle));
      final knownHalDistanceM = (isCalibrationBench || hasLiveHardwareDiopters)
          ? nextFocusDistanceM
          : null;
      final updatedDof = _currentState.computeActiveSensorDofZone(
        _bridge,
        focusDistanceMOverride: nextFocusDistanceM,
      );
      final spotOnly = !_currentState.canTapToFocus;
      _setState(
        _currentState.copyWith(
          isAutoFocus: true,
          focusDistanceM: nextFocusDistanceM,
          focusExposureHud: _currentState.focusExposureHud.copyWith(
            focusReticleNormalized: reticle,
            loupeCenterNormalized: reticle,
            afLocked: false,
            afFailed: false,
            aeAfLocked: true,
            spotMeterOnly: spotOnly,
            hardwareAfState: spotOnly
                ? HardwareAfState.inactive
                : HardwareAfState.activeScan,
            halFocusDistanceM: knownHalDistanceM,
            clearHalFocusDistance: knownHalDistanceM == null,
            dofZone: updatedDof,
            lastMappedSensorRegion: region,
          ),
        ),
      );
      if (_currentState.canTapFocusOrMeter) {
        await _cameraService.setFocusMeteringPoint(
          normX: region.normX,
          normY: region.normY,
          sensorLeft: region.left,
          sensorTop: region.top,
          sensorRight: region.right,
          sensorBottom: region.bottom,
        );
      }
      _afLockedAt = _clockNow();
      _setState(
        _currentState.copyWith(
          focusExposureHud: _currentState.focusExposureHud.copyWith(
            focusReticleNormalized: reticle,
            loupeCenterNormalized: reticle,
            afLocked: !spotOnly,
            afFailed: false,
            aeAfLocked: true,
            spotMeterOnly: spotOnly,
            hardwareAfState: spotOnly
                ? HardwareAfState.inactive
                : HardwareAfState.focusedLocked,
            halFocusDistanceM: knownHalDistanceM,
            clearHalFocusDistance: knownHalDistanceM == null,
            lastMappedSensorRegion: region,
          ),
        ),
      );
      await _cameraService.setAeAfLock(locked: true);
      return;
    }

    final keepAfLocked =
        _currentState.canTapToFocus &&
        (nextLocked || _currentState.focusExposureHud.afLocked);
    if (keepAfLocked) {
      _afLockedAt = _clockNow();
    }
    final retainedHalM = (isCalibrationBench || hasLiveHardwareDiopters)
        ? _currentState.focusDistanceM
        : null;
    _setState(
      _currentState.copyWith(
        focusExposureHud: _currentState.focusExposureHud.copyWith(
          focusReticleNormalized: reticle,
          loupeCenterNormalized: reticle,
          afLocked: keepAfLocked,
          afFailed: false,
          aeAfLocked: nextLocked,
          hardwareAfState: (nextLocked && _currentState.canTapToFocus)
              ? HardwareAfState.focusedLocked
              : _currentState.focusExposureHud.hardwareAfState,
          halFocusDistanceM: retainedHalM,
          clearHalFocusDistance: retainedHalM == null,
        ),
      ),
    );
    await _cameraService.setAeAfLock(locked: nextLocked);
  }

  /// Clears any active tap-to-focus/meter reticle, unlocks `AE·AF L` (while preserving
  /// active manual exposure), and restores smart default focus.
  Future<void> clearTapFocusReticle() async {
    _focusTapEpoch += 1;
    _pendingLiveFrameSceneChanged = false;
    _pendingLiveFrameSceneChangeTapEpoch =
        FilmicStudioController._invalidFocusTapEpoch;
    _tapTargetsDetectedFace = false;
    _clearAfLockTrackingState();
    _isSubjectTrackerLatched = false;
    _bridge.resetAfSubjectTracker();
    const sensorMidpointDivisor = 2;
    final wasLocked = _currentState.focusExposureHud.aeAfLocked;
    final tracked = _currentState.focusExposureHud.trackedSubject;
    final hasTrackedSubject = tracked != null && tracked.trackingLocked;
    final defaultTarget = hasTrackedSubject
        ? Offset(tracked.centerXNorm, tracked.centerYNorm)
        : const Offset(
            LayoutConstants.verticalCenterRatio,
            LayoutConstants.verticalCenterRatio,
          );
    final caps = _currentState.hardwareCapabilities;
    final fullSensorWidth = caps.sensorWidth > 0
        ? caps.sensorWidth
        : LayoutConstants.defaultMainCameraPixelWidth;
    final fullSensorHeight = caps.sensorHeight > 0
        ? caps.sensorHeight
        : LayoutConstants.defaultMainCameraPixelHeight;
    final defaultRegion = hasTrackedSubject
        ? _mapNormalizedPointToSensorRegion(defaultTarget)
        : SensorRegion(
            left: 0,
            top: 0,
            right: fullSensorWidth,
            bottom: fullSensorHeight,
            centerX: fullSensorWidth ~/ sensorMidpointDivisor,
            centerY: fullSensorHeight ~/ sensorMidpointDivisor,
            normX: LayoutConstants.verticalCenterRatio,
            normY: LayoutConstants.verticalCenterRatio,
          );
    _setState(
      _currentState.copyWith(
        focusExposureHud: _currentState.focusExposureHud.copyWith(
          clearFocusReticle: true,
          clearTrackingAnchor: true,
          loupeCenterNormalized: defaultTarget,
          afLocked: false,
          afFailed: false,
          aeAfLocked: false,
          hardwareAfState: HardwareAfState.inactive,
          lastMappedSensorRegion: defaultRegion,
        ),
      ),
    );
    if (wasLocked) {
      await _cameraService.setAeAfLock(locked: false);
    }
    await _cameraService.setFocusMeteringPoint(
      normX: defaultRegion.normX,
      normY: defaultRegion.normY,
      sensorLeft: defaultRegion.left,
      sensorTop: defaultRegion.top,
      sensorRight: defaultRegion.right,
      sensorBottom: defaultRegion.bottom,
      continuousTracking: true,
    );
    await _evaluateAfTrackingOnCurrentLiveFrame();
  }

  /// Drives manual focus (`MF`) with the 5×/10× Focus Loupe and focus peaking active,
  /// recomputes the thin-lens [DepthOfFieldZone], and forwards diopters to the HAL (`S5`).
  Future<void> setManualFocusWithLoupe(
    double focusDistanceM, {
    FocusLoupeMagnification loupe = FocusLoupeMagnification.x5,
  }) async {
    if (!_currentState.canControlManualFocus) {
      return;
    }
    _focusTapEpoch += 1;
    _clearAfLockTrackingState();
    _isSubjectTrackerLatched = false;
    _bridge.resetAfSubjectTracker();
    final clampedM = focusDistanceM.clamp(
      minManualFocusDistanceM,
      maxManualFocusDistanceM,
    );
    final activeLoupe = loupe == FocusLoupeMagnification.off
        ? (_currentState.focusExposureHud.activeLoupe ==
                  FocusLoupeMagnification.x10
              ? FocusLoupeMagnification.x10
              : FocusLoupeMagnification.x5)
        : loupe;
    final caps = _currentState.hardwareCapabilities;
    final focusScale = FocusScaleMode.fromCalibration(
      caps.focusDistanceCalibration,
    );
    final dofZone = _currentState.computeActiveSensorDofZone(
      _bridge,
      focusDistanceMOverride: clampedM,
    );
    final rawDiopters = AppConstants.isInfinityFocus(clampedM)
        ? 0.0
        : (1.0 / clampedM);
    final maxDiopters = caps.minFocusDistanceDiopters > 0.0
        ? caps.minFocusDistanceDiopters
        : (1.0 / minManualFocusDistanceM);
    final diopters = rawDiopters.clamp(0.0, maxDiopters);

    var updatedRecipe = _currentState.activeRecipe;
    _peakingSensitivityBeforeLoupe ??= updatedRecipe.peakingSensitivity;
    if (updatedRecipe.peakingSensitivity <=
        LayoutConstants.peakingSensitivityThreshold) {
      updatedRecipe = _bridge.sanitize(
        updatedRecipe.copyWith(
          peakingSensitivity: LayoutConstants.peakingDefaultSensitivity,
        ),
      );
    }

    final hud = _currentState.focusExposureHud;
    final activeLoupeCenter = hud.effectiveLoupeCenterNormalized;
    final syncedEditDoc = identical(updatedRecipe, _currentState.activeRecipe)
        ? (document: null, clear: false)
        : _resolveUpdatedEditDocument(updatedRecipe);
    _setState(
      _currentState.copyWith(
        isAutoFocus: false,
        focusDistanceM: clampedM,
        activeRecipe: updatedRecipe,
        activeEditDocument: syncedEditDoc.document,
        clearActiveEditDocument: syncedEditDoc.clear,
        focusExposureHud: hud.copyWith(
          clearFocusReticle: !hud.aeAfLocked,
          clearTrackingAnchor: !hud.aeAfLocked,
          loupeCenterNormalized: activeLoupeCenter,
          afLocked: false,
          afFailed: false,
          hardwareAfState: HardwareAfState.inactive,
          isMfDialActive: true,
          activeLoupe: activeLoupe,
          focusScale: focusScale,
          halFocusDistanceM: clampedM,
          dofZone: dofZone,
        ),
      ),
    );
    await _dispatchManualFocusLatestWins(diopters);
  }

  /// Toggles the active Focus Loupe between `5×` and `10×` punch-in (`S5`).
  void toggleFocusLoupeMagnification() {
    final nextLoupe =
        _currentState.focusExposureHud.activeLoupe.toggledActiveMagnification;
    _setState(
      _currentState.copyWith(
        focusExposureHud: _currentState.focusExposureHud.copyWith(
          isMfDialActive: true,
          activeLoupe: nextLoupe,
        ),
      ),
    );
  }

  /// Releases the Focus Loupe (`5×`/`10×`) back to full view when the `MF` dial gesture ends (`S5`).
  void endManualFocusGesture() {
    _mfLoupeAutoHideTimer?.cancel();
    _mfLoupeAutoHideTimer = null;
    final restoredSensitivity =
        _peakingSensitivityBeforeLoupe ??
        LayoutConstants.peakingDisabledSensitivity;
    final updatedRecipe = _bridge.sanitize(
      _currentState.activeRecipe.copyWith(
        peakingSensitivity: restoredSensitivity,
      ),
    );
    final syncedEditDoc = _resolveUpdatedEditDocument(updatedRecipe);
    try {
      _setState(
        _currentState.copyWith(
          activeRecipe: updatedRecipe,
          activeEditDocument: syncedEditDoc.document,
          clearActiveEditDocument: syncedEditDoc.clear,
          focusExposureHud: _currentState.focusExposureHud.copyWith(
            isMfDialActive: false,
            activeLoupe: FocusLoupeMagnification.off,
          ),
        ),
      );
    } finally {
      _peakingSensitivityBeforeLoupe = null;
    }
    _refreshViewfinder();
  }

  /// Double-tap on the `MF` dial or Zone Focus badge snaps focus to the hyperfocal distance (`S5`).
  Future<void> snapFocusToHyperfocal() async {
    if (!_currentState.canControlManualFocus) {
      return;
    }
    _focusTapEpoch += 1;
    _clearAfLockTrackingState();
    if (_currentState.focusExposureHud.isMfDialActive) {
      endManualFocusGesture();
    }
    final currentDof = _currentState.computeActiveSensorDofZone(_bridge);
    final hyperfocalM = currentDof.hyperfocalDistanceM < minManualFocusDistanceM
        ? minManualFocusDistanceM
        : currentDof.hyperfocalDistanceM;
    final hyperfocalDof = _currentState.computeActiveSensorDofZone(
      _bridge,
      focusDistanceMOverride: hyperfocalM,
    );
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    final hud = _currentState.focusExposureHud;
    _setState(
      _currentState.copyWith(
        isAutoFocus: false,
        focusDistanceM: hyperfocalM,
        focusExposureHud: hud.copyWith(
          clearFocusReticle: !hud.aeAfLocked,
          clearTrackingAnchor: !hud.aeAfLocked,
          afLocked: false,
          afFailed: false,
          hardwareAfState: HardwareAfState.inactive,
          halFocusDistanceM: hyperfocalM,
          dofZone: hyperfocalDof,
        ),
      ),
    );
    await _dispatchManualFocusLatestWins(
      AppConstants.isInfinityFocus(hyperfocalM) ? 0.0 : (1.0 / hyperfocalM),
    );
  }

  /// Drives hardware sensor `SENSOR_EXPOSURE_TIME` and `SENSOR_SENSITIVITY` from the
  /// `SS`/`ISO` dials within the device's `exposureTimeRangeNs`/`isoRange`, and
  /// updates the camera shake warning (`S5`).
  Future<void> setManualSensorExposure({
    int? shutterDenominator,
    double? shutterSpeedSeconds,
    int? iso,
  }) async {
    final requestedSeconds =
        shutterSpeedSeconds ??
        (shutterDenominator != null && shutterDenominator > 0
            ? 1.0 / shutterDenominator
            : _currentState.shutterSpeedS);
    final requestedNs = (requestedSeconds * nanosecondsPerSecond).round();
    final hwExpRange = _currentState.hardwareCapabilities.exposureTimeRangeNs;
    final clampedNs = hwExpRange.isSupported
        ? requestedNs.clamp(hwExpRange.minNs, hwExpRange.maxNs)
        : requestedNs.clamp(
            defaultMinManualExposureTimeNs,
            nanosecondsPerSecond,
          );
    final effectiveSeconds = clampedNs / nanosecondsPerSecond;

    final requestedIso = iso ?? _currentState.activeRecipe.iso;
    final hwIsoRange = _currentState.hardwareCapabilities.isoRange;
    final clampedIso = requestedIso.clamp(
      hwIsoRange.effectiveMinIso,
      hwIsoRange.effectiveMaxIso,
    );

    final sanitized = _bridge.sanitize(
      _currentState.activeRecipe.copyWith(
        exposureTimeNs: BigInt.from(clampedNs),
        iso: clampedIso,
      ),
    );
    final shakeWarning = _evaluateCameraShakeWarning(
      shutterSeconds: effectiveSeconds,
      equivalentFocalMm: _currentState.effectiveLensFocalMm,
      gyroRadPerSec: _currentState.gyroMotionMagnitude,
    );

    final isAdjustingShutterOnly =
        (shutterSpeedSeconds != null || shutterDenominator != null) &&
        iso == null;
    final isAdjustingIsoOnly =
        iso != null &&
        shutterSpeedSeconds == null &&
        shutterDenominator == null;
    final keepShutterPriority =
        _currentState.exposureControlMode ==
            ExposureControlMode.shutterPriority &&
        isAdjustingShutterOnly;
    final keepIsoPriority =
        _currentState.exposureControlMode == ExposureControlMode.isoPriority &&
        isAdjustingIsoOnly;

    _resetDisplayedAutoExposureTimers();
    final syncedEditDoc = _resolveUpdatedEditDocument(sanitized);
    if (keepShutterPriority || keepIsoPriority) {
      _setState(
        _currentState.copyWith(
          isAutoExposure: true,
          exposureControlMode: _currentState.exposureControlMode,
          shutterSpeedS: effectiveSeconds,
          activeRecipe: sanitized,
          activeEditDocument: syncedEditDoc.document,
          clearActiveEditDocument: syncedEditDoc.clear,
          clearDisplayedAutoExposure: true,
          focusExposureHud: _currentState.focusExposureHud.copyWith(
            cameraShakeWarning: shakeWarning,
          ),
        ),
      );
      syncHardwareAutoExposureLimits();
      recomputeBoundedAutoExposure();
      _refreshViewfinder();
      return;
    }

    _setState(
      _currentState.copyWith(
        isAutoExposure: false,
        exposureControlMode: ExposureControlMode.manual,
        shutterSpeedS: effectiveSeconds,
        activeRecipe: sanitized,
        activeEditDocument: syncedEditDoc.document,
        clearActiveEditDocument: syncedEditDoc.clear,
        clearDisplayedAutoExposure: true,
        focusExposureHud: _currentState.focusExposureHud.copyWith(
          cameraShakeWarning: shakeWarning,
        ),
      ),
    );
    await _dispatchManualExposureLatestWins(
      exposureTimeNs: clampedNs,
      iso: clampedIso,
    );
  }

  /// Switches the active exposure priority mode (`AE`, `Tv`, `ISO`, `M`),
  /// pushing bounded shutter/ISO locks directly to the native HAL and Rust AE solver.
  Future<void> setExposureControlMode(ExposureControlMode mode) async {
    switch (mode) {
      case ExposureControlMode.auto:
        await setAutoExposure(true);
      case ExposureControlMode.manual:
        await setAutoExposure(false);
      case ExposureControlMode.shutterPriority:
        if (_currentState.exposureControlMode ==
                ExposureControlMode.shutterPriority &&
            _currentState.isAutoExposure) {
          return;
        }
        unawaited(
          FilmicHapticService.instance.trigger(HapticPattern.dialDetent),
        );
        final wasAuto = _currentState.isAutoExposure;
        final hwExpRange =
            _currentState.hardwareCapabilities.exposureTimeRangeNs;
        final requestedNs =
            (_currentState.displayedShutterSpeedS * nanosecondsPerSecond)
                .round();
        final clampedNs = hwExpRange.isSupported
            ? requestedNs.clamp(hwExpRange.minNs, hwExpRange.maxNs)
            : requestedNs.clamp(
                defaultMinManualExposureTimeNs,
                nanosecondsPerSecond,
              );
        final lockedShutterS = clampedNs / nanosecondsPerSecond;
        final sanitized = _bridge.sanitize(
          _currentState.activeRecipe.copyWith(
            exposureTimeNs: BigInt.from(clampedNs),
          ),
        );
        _resetDisplayedAutoExposureTimers();
        final syncedEditDoc = _resolveUpdatedEditDocument(sanitized);
        _setState(
          _currentState.copyWith(
            isAutoExposure: true,
            exposureControlMode: ExposureControlMode.shutterPriority,
            activeDial: ManualDialParameter.shutterSpeed,
            shutterSpeedS: lockedShutterS,
            activeRecipe: sanitized,
            activeEditDocument: syncedEditDoc.document,
            clearActiveEditDocument: syncedEditDoc.clear,
            clearDisplayedAutoExposure: true,
          ),
        );
        if (!wasAuto) {
          await _dispatchManualExposureLatestWins(exposureTimeNs: 0, iso: 0);
          await _cameraService.setAeAfLock(locked: false);
        }
        syncHardwareAutoExposureLimits();
        recomputeBoundedAutoExposure();
        _refreshViewfinder();
      case ExposureControlMode.isoPriority:
        if (_currentState.exposureControlMode ==
                ExposureControlMode.isoPriority &&
            _currentState.isAutoExposure) {
          return;
        }
        unawaited(
          FilmicHapticService.instance.trigger(HapticPattern.dialDetent),
        );
        final wasAuto = _currentState.isAutoExposure;
        final hwIsoRange = _currentState.hardwareCapabilities.isoRange;
        final lockedIso = _currentState.displayedExposureIso.clamp(
          hwIsoRange.effectiveMinIso,
          hwIsoRange.effectiveMaxIso,
        );
        final sanitized = _bridge.sanitize(
          _currentState.activeRecipe.copyWith(iso: lockedIso),
        );
        _resetDisplayedAutoExposureTimers();
        final syncedEditDoc = _resolveUpdatedEditDocument(sanitized);
        _setState(
          _currentState.copyWith(
            isAutoExposure: true,
            exposureControlMode: ExposureControlMode.isoPriority,
            activeDial: ManualDialParameter.isoSensitivity,
            activeRecipe: sanitized,
            activeEditDocument: syncedEditDoc.document,
            clearActiveEditDocument: syncedEditDoc.clear,
            clearDisplayedAutoExposure: true,
          ),
        );
        if (!wasAuto) {
          await _dispatchManualExposureLatestWins(exposureTimeNs: 0, iso: 0);
          await _cameraService.setAeAfLock(locked: false);
        }
        syncHardwareAutoExposureLimits();
        recomputeBoundedAutoExposure();
        _refreshViewfinder();
    }
  }

  /// Toggles between Auto Exposure/Auto ISO (`AE`) and Manual Exposure (`M`).
  Future<void> toggleAutoExposure() async {
    await setAutoExposure(!_currentState.isAutoExposure);
  }

  /// Enables or disables Auto Exposure / Auto ISO (`AE`).
  ///
  /// When enabled, restores the active film stock's nominal box ISO and 1/125s
  /// auto-exposure baseline and unlocks `AE·AF L`.
  Future<void> setAutoExposure(bool enabled) async {
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    if (!enabled) {
      final nextDial =
          _currentState.activeDial == ManualDialParameter.exposureComp
          ? ManualDialParameter.shutterSpeed
          : _currentState.activeDial;
      _resetDisplayedAutoExposureTimers();
      _setState(
        _currentState.copyWith(
          isAutoExposure: false,
          exposureControlMode: ExposureControlMode.manual,
          activeDial: nextDial,
          isAutoExposureBounded: false,
          isAutoExposureShutterBounded: false,
          isAutoExposureIsoBounded: false,
          clearDisplayedAutoExposure: true,
        ),
      );
      syncHardwareAutoExposureLimits();
      return;
    }
    const autoShutterSeconds = AppConstants.defaultShutterSpeedS;
    final autoShutterNs = (autoShutterSeconds * nanosecondsPerSecond).round();
    final stockBoxIso = _currentState.activeStockPreset.isoNative;
    final hwEvRange =
        _currentState.hardwareCapabilities.exposureCompensationRangeStops;
    final minEv = hwEvRange.minEv < 0.0
        ? math.max(minHudExposureBiasEv, hwEvRange.minEv)
        : minHudExposureBiasEv;
    final maxEv = hwEvRange.maxEv > 0.0
        ? math.min(maxHudExposureBiasEv, hwEvRange.maxEv)
        : maxHudExposureBiasEv;
    final nextExposureBiasEv = _currentState.activeRecipe.exposureCompensation
        .clamp(minEv, maxEv);
    final sanitized = _bridge.sanitize(
      _currentState.activeRecipe.copyWith(
        exposureTimeNs: BigInt.from(autoShutterNs),
        iso: stockBoxIso,
        exposureCompensation: nextExposureBiasEv,
      ),
    );
    final shakeWarning = _evaluateCameraShakeWarning(
      shutterSeconds: autoShutterSeconds,
      equivalentFocalMm: _currentState.effectiveLensFocalMm,
      gyroRadPerSec: _currentState.gyroMotionMagnitude,
    );
    final nextDial =
        (_currentState.activeDial == ManualDialParameter.shutterSpeed ||
            _currentState.activeDial == ManualDialParameter.isoSensitivity)
        ? ManualDialParameter.exposureComp
        : _currentState.activeDial;
    _resetDisplayedAutoExposureTimers();
    final syncedEditDoc = _resolveUpdatedEditDocument(sanitized);
    _setState(
      _currentState.copyWith(
        isAutoExposure: true,
        exposureControlMode: ExposureControlMode.auto,
        activeDial: nextDial,
        shutterSpeedS: autoShutterSeconds,
        activeRecipe: sanitized,
        activeEditDocument: syncedEditDoc.document,
        clearActiveEditDocument: syncedEditDoc.clear,
        clearDisplayedAutoExposure: true,
        hasManualEvOverride: FilmicStudioController._computeHasManualEvOverride(
          sanitized,
          _currentState.activePushPullStop,
        ),
        focusExposureHud: _currentState.focusExposureHud.copyWith(
          aeAfLocked: false,
          exposureBiasEv: nextExposureBiasEv,
          cameraShakeWarning: shakeWarning,
        ),
      ),
    );
    await _dispatchManualExposureLatestWins(exposureTimeNs: 0, iso: 0);
    await _cameraService.setAeAfLock(locked: false);
    await _dispatchExposureBiasLatestWins(nextExposureBiasEv);
    syncHardwareAutoExposureLimits();
    recomputeBoundedAutoExposure();
    _refreshViewfinder();
  }
}

final class _LatestManualFocusQueue {
  double? pendingDiopters;
  Future<void>? activeDrain;
}

final class _LatestManualExposureQueue {
  ({int exposureTimeNs, int iso})? pending;
  Future<void>? activeDrain;
}
