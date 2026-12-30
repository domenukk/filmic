part of 'filmic_controller.dart';

/// S3 Live Stream Physical Lens Routing, Pinch-to-Zoom, and Double-Tap Zoom
/// extension methods on [FilmicStudioController].
extension FilmicStudioControllerFocusExposureX on FilmicStudioController {
  /// Selects the device-specific focal stop [target] (planned in Rust by `plan_focal_stops`)
  /// and sequences optical zoom + physical camera switching (`S3`):
  /// - When zooming IN from an outer (wider) physical camera to an inner
  ///   (telephoto) physical camera, zooms IN on the outer camera to the
  ///   handoff magnification first (`min(targetFocal, nextEquiv) / prevEquiv`),
  ///   then switches to the inner physical camera and sets its target crop.
  /// - Keeps `focusExposureHud.activePhysicalCameraId` pinned to the camera actually
  ///   streaming until `selectPhysicalCamera` succeeds, so the viewfinder crop is always
  ///   computed for the sensor delivering frames.
  /// - While recording video the platform can't switch cameras; the stop is then framed as a
  ///   digital crop of the streaming camera (never wider than its native field of view).
  Future<void> selectFocalStopWithRouting(LensRoute target) async {
    _macroHandoffReturnFocalMm = null;
    _macroHandoffReturnCameraId = null;
    _macroHandoffExitDistanceM = null;
    _resetMacroHandoffGuards();
    final defaultStop = sessionDefaultFocalStop;
    _userPinnedNonDefaultLens =
        defaultStop == null || !isExactFocalStopMatch(defaultStop, target);
    _userPinnedCustomZoom = _isPinchGestureActive || !target.isNativeStop;
    await _routeLensCoalesced(target, isManualUserSelection: true);
  }

  Future<void> _routeLensCoalesced(
    LensRoute target, {
    required bool isManualUserSelection,
  }) async {
    if (_session == null) {
      return;
    }
    if (isManualUserSelection) {
      _hasUserSelectedLens = true;
    }
    final hadPending = _pendingLensTarget != null;
    _pendingLensTarget = target;
    _pendingLensIsManualSelection = hadPending
        ? (_pendingLensIsManualSelection || isManualUserSelection)
        : isManualUserSelection;
    if (_isRoutingLens) {
      _lensRouteCallEpoch += 1;
      final updatedDof = _currentState.computeActiveSensorDofZone(
        _bridge,
        routeOverride: target,
      );
      _setState(
        _currentState.copyWith(
          lensFocalMm: target.framedFocalMm,
          focusExposureHud: _currentState.focusExposureHud.copyWith(
            dofZone: updatedDof,
          ),
        ),
      );
      final drain = _lensRoutingDrainCompleter;
      if (drain != null) {
        await drain.future;
      }
      return;
    }
    final drainCompleter = Completer<void>();
    _lensRoutingDrainCompleter = drainCompleter;
    _isRoutingLens = true;
    try {
      while (_pendingLensTarget != null && _session != null) {
        final next = _pendingLensTarget!;
        final nextManual = _pendingLensIsManualSelection;
        _pendingLensTarget = null;
        _pendingLensIsManualSelection = false;
        await _selectFocalStopWithRoutingInternal(
          next,
          isManualUserSelection: nextManual,
        );
      }
      if (_session != null) {
        recomputeBoundedAutoExposure();
      }
    } finally {
      _isRoutingLens = false;
      if (identical(_lensRoutingDrainCompleter, drainCompleter)) {
        _lensRoutingDrainCompleter = null;
      }
      if (!drainCompleter.isCompleted) {
        drainCompleter.complete();
      }
    }
  }

  Future<void> _selectFocalStopWithRoutingInternal(
    LensRoute target, {
    required bool isManualUserSelection,
  }) async {
    if (_session == null) {
      return;
    }
    _isSessionLensSettled = true;
    if (isManualUserSelection) {
      _hasUserSelectedLens = true;
    }
    final routeEpoch = ++_lensRouteCallEpoch;
    final targetFocalMm = target.framedFocalMm;
    final previousRoute = _currentState.activeLensRoute;
    final hudPreviousCameraId =
        _currentState.focusExposureHud.activePhysicalCameraId;
    final committedHardwareCameraId =
        _currentState.feedSourceMode == CameraFeedSourceMode.webOrDeviceCamera
        ? _hardwareActivePhysicalCameraId
        : null;
    final rawPreviousCameraId =
        committedHardwareCameraId ?? hudPreviousCameraId;
    final effectivePreviousCameraId =
        rawPreviousCameraId ?? previousRoute?.physicalCameraId;
    final previousEquivMm =
        _currentState.equivalentFocalMmForCamera(effectivePreviousCameraId) ??
        previousRoute?.equivalentFocalMm ??
        _currentState.effectiveLensFocalMm;
    final isCrossCameraSwitch =
        effectivePreviousCameraId != null &&
        target.physicalCameraId != effectivePreviousCameraId;

    final updatedDof = _currentState.computeActiveSensorDofZone(
      _bridge,
      routeOverride: target,
    );
    final shakeWarning = _evaluateCameraShakeWarning(
      shutterSeconds: _currentState.shutterSpeedS,
      equivalentFocalMm: targetFocalMm,
      gyroRadPerSec: _currentState.gyroMotionMagnitude,
    );
    final isLiveContinuousPinch = _isPinchGestureActive;
    final hud = _currentState.focusExposureHud;
    if (!hud.aeAfLocked) {
      _afLockedDistanceM = null;
      _afLockedPeakSharpness = null;
    }
    _setState(
      _currentState.copyWith(
        lensFocalMm: targetFocalMm,
        focusExposureHud: hud.copyWith(
          activePhysicalCameraId: isCrossCameraSwitch
              ? effectivePreviousCameraId
              : target.physicalCameraId,
          afLocked: hud.aeAfLocked ? hud.afLocked : false,
          afFailed: false,
          hardwareAfState: hud.aeAfLocked
              ? hud.hardwareAfState
              : (hud.focusReticleNormalized != null && _currentState.isAutoFocus
                    ? HardwareAfState.activeScan
                    : HardwareAfState.inactive),
          dofZone: updatedDof,
          cameraShakeWarning: shakeWarning,
          isPinchZooming: isLiveContinuousPinch,
        ),
      ),
    );
    final isCameraIdChanging =
        target.physicalCameraId != rawPreviousCameraId ||
        (committedHardwareCameraId == null &&
            target.physicalCameraId != hudPreviousCameraId);
    final isRecordingClip =
        _cameraService.isRecordingVideo ||
        _currentState.recordingState is RecordingActive;
    final canSwitchCamera =
        !isRecordingClip || _cameraService.supportsCameraSwitchWhileRecording;
    if (isCameraIdChanging && canSwitchCamera) {
      _cameraSwitchEpoch += 1;
      _cameraSwitchStartedAt = DateTime.now();
      _lastLiveCameraFrame = null;
      _pendingLiveCameraFrame = null;
      _isSubjectTrackerLatched = false;
      _bridge.resetAfSubjectTracker();
    }
    syncHardwareAutoExposureLimits();
    recomputeBoundedAutoExposure();
    if (!isLiveContinuousPinch ||
        _currentState.feedSourceMode == CameraFeedSourceMode.calibrationBench) {
      _refreshViewfinder();
    }

    if (isCameraIdChanging && canSwitchCamera) {
      await _switchPhysicalCameraForFocalStop(
        target: target,
        targetFocalMm: targetFocalMm,
        isCrossCameraSwitch: isCrossCameraSwitch,
        previousRoute: previousRoute,
        previousEquivMm: previousEquivMm,
        routeEpoch: routeEpoch,
      );
    }
    await _applyActiveViewfinderZoom(
      sameCameraZoomInDeferAllowed: !isCameraIdChanging,
    );
    if (routeEpoch == _lensRouteCallEpoch && !_isPinchGestureActive) {
      _scheduleOpticalAfReconvergence(routeEpoch: routeEpoch);
    }
  }

  Future<void> _switchPhysicalCameraForFocalStop({
    required LensRoute target,
    required double targetFocalMm,
    required bool isCrossCameraSwitch,
    required LensRoute? previousRoute,
    required double previousEquivMm,
    required int routeEpoch,
  }) async {
    clearFailedCaptureStatus();
    final priorSwitch = _activeCameraSwitchFuture;
    if (priorSwitch != null) {
      await priorSwitch;
    }
    final activeGrab = _activeHardwareGrabCompleter;
    if (activeGrab != null) {
      await activeGrab.future;
    }
    final switchCompleter = Completer<void>();
    _activeCameraSwitchFuture = switchCompleter.future;
    var switched = false;
    try {
      if (isCrossCameraSwitch) {
        await _performCrossCameraPreSwitchZoom(
          targetFocalMm: targetFocalMm,
          route: target,
          previousRoute: previousRoute,
          previousEquivMm: previousEquivMm,
        );
      }
      try {
        switched = await _cameraService.selectPhysicalCamera(
          target.physicalCameraId,
        );
        if (switched) {
          _hardwareActivePhysicalCameraId =
              _cameraService.capabilities.activePhysicalCameraId ??
              target.physicalCameraId;
        }
      } catch (err, st) {
        debugPrint(
          'FilmicStudioController: selectPhysicalCamera failed: $err\n$st',
        );
      }
    } finally {
      if (identical(_activeCameraSwitchFuture, switchCompleter.future)) {
        _activeCameraSwitchFuture = null;
      }
      if (!switchCompleter.isCompleted) {
        switchCompleter.complete();
      }
    }
    final isBenchMode =
        _currentState.feedSourceMode == CameraFeedSourceMode.calibrationBench;
    final stayingOnSwitchedCamera =
        switched &&
        _pendingLensTarget?.physicalCameraId == target.physicalCameraId;
    if ((switched || isBenchMode) &&
        (routeEpoch == _lensRouteCallEpoch || stayingOnSwitchedCamera) &&
        _currentState.availablePhysicalCameras.any(
          (cam) => cam.cameraId == target.physicalCameraId,
        )) {
      _lastSentNativeZoomFactor = LayoutConstants.unscaledCropFactor;
      final nextCaps = _cameraService.capabilities;
      final mergedApertures = nextCaps.hasCameraHardware
          ? Map<String, double>.unmodifiable(<String, double>{
              ..._currentState.cameraApertureFNumbers,
              ..._probeCameraApertures(nextCaps),
            })
          : _currentState.cameraApertureFNumbers;
      final targetAperture =
          (nextCaps.hasCameraHardware ? nextCaps.apertureFNumber : null) ??
          mergedApertures[target.physicalCameraId];
      _setState(
        _withCurrentLivePreviewSurface(
          _currentState.copyWith(
            hardwareCapabilities: nextCaps.hasCameraHardware
                ? nextCaps
                : _currentState.hardwareCapabilities,
            cameraApertureFNumbers: mergedApertures,
            liveApertureFNumber: targetAperture,
            clearLiveApertureFNumber: targetAperture == null,
            focusExposureHud: _currentState.focusExposureHud.copyWith(
              activePhysicalCameraId: target.physicalCameraId,
              clearLastMappedSensorRegion: true,
            ),
          ),
        ),
      );
      syncCameraStateAfterHardwareSwitch(isCameraFlip: false);
    }
  }

  /// Synchronizes exposure (`AE` guardrails + EV compensation vs manual `SS`/`ISO`),
  /// focus (`AF` + `AE·AF L` vs manual focus diopters or fixed-focus fallback),
  /// focus scale calibration, thin-lens DoF zone, and flash/torch after a physical
  /// camera switch, front/back flip, or stream reconfiguration.
  void syncCameraStateAfterHardwareSwitch({bool isCameraFlip = false}) {
    final caps = _currentState.hardwareCapabilities;
    final isBenchMode =
        _currentState.feedSourceMode == CameraFeedSourceMode.calibrationBench;
    final focusScale = isBenchMode
        ? FocusScaleMode.metric
        : FocusScaleMode.fromCalibration(caps.focusDistanceCalibration);

    // 1. Focus mode (`AF` vs `MF`) and `AE·AF L` synchronization on the new sensor:
    var nextIsAutoFocus = _currentState.isAutoFocus;
    var nextActiveDial = _currentState.activeDial;
    if (!nextIsAutoFocus) {
      final newCameraSupportsManualFocus =
          isBenchMode || !caps.hasCameraHardware || caps.supportsManualFocus;
      if (!newCameraSupportsManualFocus) {
        if (_currentState.focusExposureHud.isMfDialActive ||
            _currentState.focusExposureHud.activeLoupe !=
                FocusLoupeMagnification.off ||
            _peakingSensitivityBeforeLoupe != null) {
          endManualFocusGesture();
        }
        nextIsAutoFocus = true;
        if (nextActiveDial == ManualDialParameter.focusDistance) {
          nextActiveDial = _currentState.isAutoExposure
              ? ManualDialParameter.exposureComp
              : ManualDialParameter.shutterSpeed;
        }
        _clearPendingManualFocusQueue();
        unawaited(_cameraService.setManualFocus(focusDioptersOrNorm: -1.0));
        unawaited(_cameraService.setAutoFocus());
      } else {
        final clampedFocusM = _currentState.focusDistanceM.clamp(
          minManualFocusDistanceM,
          maxManualFocusDistanceM,
        );
        final rawDiopters = AppConstants.isInfinityFocus(clampedFocusM)
            ? 0.0
            : (1.0 / clampedFocusM);
        final maxDiopters = caps.minFocusDistanceDiopters > 0.0
            ? caps.minFocusDistanceDiopters
            : (1.0 / minManualFocusDistanceM);
        final diopters = rawDiopters.clamp(0.0, maxDiopters);
        _clearPendingManualFocusQueue();
        unawaited(_cameraService.setManualFocus(focusDioptersOrNorm: diopters));
      }
    } else if (!isCameraFlip && _currentState.focusExposureHud.aeAfLocked) {
      unawaited(_cameraService.setAeAfLock(locked: true));
    }

    // 2. Exposure mode (`AE` vs manual `SS`/`ISO`) synchronization on the new sensor:
    var nextShutterSpeedS = _currentState.shutterSpeedS;
    var nextRecipe = _currentState.activeRecipe;
    var nextExposureBiasEv = _currentState.focusExposureHud.exposureBiasEv;
    var evWasClamped = false;
    if (!_currentState.isAutoExposure) {
      final requestedNs = (_currentState.shutterSpeedS * nanosecondsPerSecond)
          .round();
      final hwExpRange = caps.exposureTimeRangeNs;
      final clampedNs = hwExpRange.isSupported
          ? requestedNs.clamp(hwExpRange.minNs, hwExpRange.maxNs)
          : requestedNs.clamp(
              defaultMinManualExposureTimeNs,
              nanosecondsPerSecond,
            );
      nextShutterSpeedS = clampedNs / nanosecondsPerSecond;
      final hwIsoRange = caps.isoRange;
      final clampedIso = _currentState.activeRecipe.iso.clamp(
        hwIsoRange.effectiveMinIso,
        hwIsoRange.effectiveMaxIso,
      );
      if (nextRecipe.exposureTimeNs != BigInt.from(clampedNs) ||
          nextRecipe.iso != clampedIso) {
        nextRecipe = _bridge.sanitize(
          nextRecipe.copyWith(
            exposureTimeNs: BigInt.from(clampedNs),
            iso: clampedIso,
          ),
        );
      }
    } else {
      final hwEvRange = caps.exposureCompensationRangeStops;
      final minEv = hwEvRange.minEv < 0.0
          ? math.max(minHudExposureBiasEv, hwEvRange.minEv)
          : minHudExposureBiasEv;
      final maxEv = hwEvRange.maxEv > 0.0
          ? math.min(maxHudExposureBiasEv, hwEvRange.maxEv)
          : maxHudExposureBiasEv;
      nextExposureBiasEv = nextRecipe.exposureCompensation.clamp(minEv, maxEv);
      if ((nextRecipe.exposureCompensation - nextExposureBiasEv).abs() >
          LayoutConstants.fineFloatComparisonEpsilon) {
        evWasClamped = true;
        nextRecipe = _bridge.sanitize(
          nextRecipe.copyWith(exposureCompensation: nextExposureBiasEv),
        );
      }
    }

    final effectiveFocalMm = _currentState.effectiveLensFocalMm;
    final updatedDof = _currentState.computeActiveSensorDofZone(_bridge);
    final shakeWarning = _evaluateCameraShakeWarning(
      shutterSeconds: nextShutterSpeedS,
      equivalentFocalMm: effectiveFocalMm,
      gyroRadPerSec: _currentState.gyroMotionMagnitude,
    );

    final canFocusOnNewCamera = _currentState.canTapToFocus;
    if (!canFocusOnNewCamera) {
      _isSubjectTrackerLatched = false;
      _bridge.resetAfSubjectTracker();
    }
    final hudBeforeSync = _currentState.focusExposureHud;
    final hasActiveReticle = hudBeforeSync.focusReticleNormalized != null;
    final spotOnlyAfterSwitch = hasActiveReticle
        ? (!canFocusOnNewCamera && _currentState.canTapToMeterExposure)
        : false;
    _resetDisplayedAutoExposureTimers();
    final syncedEditDoc = identical(nextRecipe, _currentState.activeRecipe)
        ? (document: null, clear: false)
        : _resolveUpdatedEditDocument(nextRecipe);
    _setState(
      _currentState.copyWith(
        isAutoFocus: nextIsAutoFocus,
        activeDial: nextActiveDial,
        shutterSpeedS: nextShutterSpeedS,
        activeRecipe: nextRecipe,
        activeEditDocument: syncedEditDoc.document,
        clearActiveEditDocument: syncedEditDoc.clear,
        clearDisplayedAutoExposure: true,
        focusExposureHud: hudBeforeSync.copyWith(
          focusScale: focusScale,
          dofZone: updatedDof,
          cameraShakeWarning: shakeWarning,
          exposureBiasEv: nextExposureBiasEv,
          spotMeterOnly: spotOnlyAfterSwitch,
          afLocked: canFocusOnNewCamera ? hudBeforeSync.afLocked : false,
          afFailed: canFocusOnNewCamera ? hudBeforeSync.afFailed : false,
          hardwareAfState: canFocusOnNewCamera
              ? hudBeforeSync.hardwareAfState
              : HardwareAfState.inactive,
          clearHalFocusDistance: !canFocusOnNewCamera,
          clearTrackedSubject: !canFocusOnNewCamera,
          clearTrackingAnchor: !canFocusOnNewCamera,
          clearLastMappedSensorRegion: true,
        ),
      ),
    );

    syncHardwareFlashConfiguration();
    syncHardwareAutoExposureLimits();
    if (!nextRecipe.smartAwb) {
      _syncHardwareWhiteBalanceLock(locked: true);
    }
    if (!_currentState.isAutoExposure) {
      _clearAutoExposureBoundedFlags();
      _clearPendingManualExposureQueue();
      final clampedNs = (nextShutterSpeedS * nanosecondsPerSecond).round();
      unawaited(
        _cameraService.setManualExposure(
          exposureTimeNs: clampedNs,
          iso: nextRecipe.iso,
        ),
      );
    } else {
      _clearPendingManualExposureQueue();
      recomputeBoundedAutoExposure();
      if (evWasClamped ||
          nextExposureBiasEv.abs() >
              LayoutConstants.exposureCompVisibleThresholdEv) {
        unawaited(_dispatchExposureBiasLatestWins(nextExposureBiasEv));
      }
    }
  }

  Future<void> _applyActiveViewfinderZoom({
    bool immediate = false,
    bool sameCameraZoomInDeferAllowed = false,
  }) async {
    _deferredNativeZoomTimer?.cancel();
    _deferredNativeZoomTimer = null;
    final isRecordingClip =
        _cameraService.isRecordingVideo ||
        _currentState.recordingState is RecordingActive;
    final holdUnscaledForPinch = _isPinchGestureActive && !isRecordingClip;
    // Crop relative to the camera actually streaming: equals the stop's own crop after a
    // successful switch, and a digital crop of the current camera while recording.
    final targetZoom =
        _currentState.framingViewMode == FramingViewMode.cropView &&
            !holdUnscaledForPinch
        ? _currentState.effectiveViewfinderCropFactor
        : LayoutConstants.unscaledCropFactor;
    final shouldDeferSameCameraZoomIn =
        sameCameraZoomInDeferAllowed &&
        !immediate &&
        !isRecordingClip &&
        !_isPinchGestureActive &&
        !_captureWorker.runsSynchronouslyInTests &&
        _currentState.liveCameraStatus is LiveCameraStreaming &&
        targetZoom > _lastSentNativeZoomFactor + 0.01;
    if (shouldDeferSameCameraZoomIn) {
      _deferredNativeZoomTimer = Timer(
        const Duration(
          milliseconds: LayoutConstants.lensCropTransitionDurationMs,
        ),
        () {
          _deferredNativeZoomTimer = null;
          if (_session != null && !_isPinchGestureActive) {
            unawaited(_applyActiveViewfinderZoom(immediate: true));
          }
        },
      );
      return;
    }
    try {
      _lastSentNativeZoomFactor = targetZoom;
      await _cameraService.setZoomFactor(targetZoom);
    } catch (err, st) {
      debugPrint('FilmicStudioController: setZoomFactor failed: $err\n$st');
    }
  }

  Future<void> _performCrossCameraPreSwitchZoom({
    required double targetFocalMm,
    required LensRoute route,
    required LensRoute? previousRoute,
    required double previousEquivMm,
  }) async {
    if (route.equivalentFocalMm > previousEquivMm && previousEquivMm > 0) {
      final handoffFocalMm = math.min(targetFocalMm, route.equivalentFocalMm);
      final outerHandoffZoom = (handoffFocalMm / previousEquivMm).clamp(
        LayoutConstants.unscaledCropFactor,
        LayoutConstants.maxViewfinderCropScale,
      );
      try {
        await _cameraService.setZoomFactor(outerHandoffZoom);
      } catch (err, st) {
        debugPrint(
          'FilmicStudioController: pre-switch setZoomFactor failed: $err\n$st',
        );
      }
    } else if (route.equivalentFocalMm < previousEquivMm &&
        previousRoute != null &&
        previousRoute.cropFactor > LayoutConstants.unscaledCropFactor) {
      try {
        await _cameraService.setZoomFactor(LayoutConstants.unscaledCropFactor);
      } catch (err, st) {
        debugPrint(
          'FilmicStudioController: pre-switch zoom-out setZoomFactor failed: $err\n$st',
        );
      }
    }
  }

  /// Steps to the next longer (`scaleFactor > 1.08`) or wider (`scaleFactor < 0.92`)
  /// device focal stop on a two-finger viewfinder pinch gesture (`S3`/`S5`).
  Future<void> pinchStepFocalLens(double scaleFactor) async {
    _isPinchGestureActive = false;
    final stops = _currentState.focalStops;
    final currentRoute = _currentState.activeLensRoute;
    final currentNearest = _currentState.activeFocalStop;
    if (stops.isEmpty || currentNearest == null) {
      return;
    }
    final currentFocal =
        currentRoute?.framedFocalMm ?? currentNearest.framedFocalMm;
    final exactIdx = stops.indexWhere(
      (stop) => isExactFocalStopMatch(stop, currentRoute),
    );
    final int targetIdx;
    if (scaleFactor > pinchStepLongerThreshold) {
      if (exactIdx >= 0) {
        targetIdx = (exactIdx + 1).clamp(0, stops.length - 1);
      } else {
        final nextIdx = stops.indexWhere(
          (stop) => stop.framedFocalMm > currentFocal,
        );
        targetIdx = nextIdx >= 0 ? nextIdx : stops.length - 1;
      }
    } else if (scaleFactor < pinchStepWiderThreshold) {
      if (exactIdx >= 0) {
        targetIdx = (exactIdx - 1).clamp(0, stops.length - 1);
      } else {
        final prevIdx = stops.lastIndexWhere(
          (stop) => stop.framedFocalMm < currentFocal,
        );
        targetIdx = prevIdx >= 0 ? prevIdx : 0;
      }
    } else {
      return;
    }
    if (exactIdx >= 0 && targetIdx == exactIdx) {
      return;
    }
    await selectFocalStopWithRouting(stops[targetIdx]);
  }

  /// Routes to [target] with latest-wins coalescing: while a route (zoom +
  /// physical camera switch) is executing, newer requests replace each other
  /// and only the most recent one runs next. Prevents overlapping
  /// `setZoomFactor` / `selectPhysicalCamera` calls from racing each other.
  Future<void> routeLensLatestWins(LensRoute target) =>
      selectFocalStopWithRouting(target);

  /// Starts a continuous pinch-to-zoom gesture anchored at the current focal length.
  void beginPinchZoom() {
    _isPinchGestureActive = true;
    _macroHandoffConditionSince = null;
    _deferredNativeZoomTimer?.cancel();
    _deferredNativeZoomTimer = null;
    final pending = _pendingLensTarget;
    _pinchStartFocalMm = pending != null
        ? pending.framedFocalMm
        : _currentState.effectiveLensFocalMm;
    final hud = _currentState.focusExposureHud;
    if (!hud.aeAfLocked) {
      _afLockedDistanceM = null;
      _afLockedPeakSharpness = null;
    }
    if (!hud.isPinchZooming || (hud.afLocked && !hud.aeAfLocked)) {
      _setState(
        _currentState.copyWith(
          focusExposureHud: hud.copyWith(
            isPinchZooming: true,
            afLocked: hud.aeAfLocked ? hud.afLocked : false,
            afFailed: false,
            hardwareAfState: hud.aeAfLocked
                ? hud.hardwareAfState
                : HardwareAfState.activeScan,
          ),
        ),
      );
    }
    final isRecordingClip =
        _cameraService.isRecordingVideo ||
        _currentState.recordingState is RecordingActive;
    if (!isRecordingClip &&
        _lastSentNativeZoomFactor >
            LayoutConstants.unscaledCropFactor + 0.005) {
      unawaited(_applyActiveViewfinderZoom(immediate: true));
    }
  }

  /// Maps the pinch gesture's cumulative [scale] (1.0 at gesture start) to a
  /// smooth continuous focal length with automatic physical camera switching.
  void updatePinchZoom(double scale) {
    _isPinchGestureActive = true;
    final startFocal = _pinchStartFocalMm ?? _currentState.effectiveLensFocalMm;
    _pinchStartFocalMm = startFocal;
    if (!scale.isFinite || scale <= 0.0) {
      return;
    }

    final prevRoute = _pendingLensTarget ?? _currentState.activeLensRoute;
    final currentCameraId =
        prevRoute?.physicalCameraId ??
        _currentState.focusExposureHud.activePhysicalCameraId;
    final isRecordingClip =
        _cameraService.isRecordingVideo ||
        _currentState.recordingState is RecordingActive;
    final lockedRecordingCamera =
        isRecordingClip && !_cameraService.supportsCameraSwitchWhileRecording;
    final minAllowedFocalMm = lockedRecordingCamera
        ? _currentState.streamingCameraEquivalentFocalMm
        : null;
    final nextRoute = _currentState.continuousRouteFor(
      startFocal * scale,
      preferredCameraId: currentCameraId,
      minAllowedFocalMm: minAllowedFocalMm,
    );
    if (nextRoute == null) {
      return;
    }
    final prevFocalMm =
        prevRoute?.framedFocalMm ?? _currentState.effectiveLensFocalMm;
    final nextFocalMm = nextRoute.framedFocalMm;
    final cameraChanged =
        prevRoute != null &&
        nextRoute.physicalCameraId != prevRoute.physicalCameraId;
    if (!cameraChanged &&
        prevFocalMm > 0.0 &&
        (nextFocalMm - prevFocalMm).abs() / prevFocalMm <
            minPinchFocalChangeRatio) {
      return;
    }

    if (_crossedContinuousDetent(
      prevFocalMm: prevFocalMm,
      nextFocalMm: nextFocalMm,
      prevCameraId: prevRoute?.physicalCameraId,
      nextCameraId: nextRoute.physicalCameraId,
      stops: _currentState.focalStops,
    )) {
      unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    }

    _isSessionLensSettled = true;
    _hasUserSelectedLens = true;
    _macroHandoffReturnFocalMm = null;
    _macroHandoffReturnCameraId = null;
    _macroHandoffExitDistanceM = null;
    _resetMacroHandoffGuards();
    _userPinnedNonDefaultLens = true;
    _userPinnedCustomZoom = true;
    // Update UI magnification synchronously on every gesture tick so GPU zoom tracks fingers
    // at 120Hz without waiting on MethodChannel round-trips.
    _setState(
      _currentState.copyWith(
        lensFocalMm: nextFocalMm,
        focusExposureHud: _currentState.focusExposureHud.copyWith(
          dofZone: _currentState.computeActiveSensorDofZone(
            _bridge,
            routeOverride: nextRoute,
          ),
          cameraShakeWarning: _evaluateCameraShakeWarning(
            shutterSeconds: _currentState.shutterSpeedS,
            equivalentFocalMm: nextFocalMm,
            gyroRadPerSec: _currentState.gyroMotionMagnitude,
          ),
          isPinchZooming: true,
        ),
      ),
    );
    if (cameraChanged || isRecordingClip || _isRoutingLens) {
      unawaited(routeLensLatestWins(nextRoute));
    } else if (_currentState.feedSourceMode ==
        CameraFeedSourceMode.calibrationBench) {
      _refreshViewfinder();
    }
  }

  bool _crossedContinuousDetent({
    required double prevFocalMm,
    required double nextFocalMm,
    required String? prevCameraId,
    required String nextCameraId,
    required List<LensRoute> stops,
  }) {
    if (prevCameraId != null && prevCameraId != nextCameraId) {
      return true;
    }
    if ((nextFocalMm - prevFocalMm).abs() <=
        LayoutConstants.fineFloatComparisonEpsilon) {
      return false;
    }
    for (final stop in stops) {
      final stopFocal = stop.framedFocalMm;
      final crossedUp = prevFocalMm < stopFocal && nextFocalMm >= stopFocal;
      final crossedDown = prevFocalMm > stopFocal && nextFocalMm <= stopFocal;
      if (crossedUp || crossedDown) {
        return true;
      }
    }
    return false;
  }

  /// Ends the current pinch-to-zoom gesture.
  void endPinchZoom() {
    _isPinchGestureActive = false;
    _pinchStartFocalMm = null;
    if (_currentState.focusExposureHud.isPinchZooming) {
      _setState(
        _currentState.copyWith(
          focusExposureHud: _currentState.focusExposureHud.copyWith(
            isPinchZooming: false,
          ),
        ),
      );
    }
    recomputeBoundedAutoExposure();
    if (!_isRoutingLens) {
      unawaited(_applyActiveViewfinderZoom(immediate: true));
      _scheduleOpticalAfReconvergence(routeEpoch: _lensRouteCallEpoch);
    }
    flushPersistedStudioSettings();
  }

  /// Double-tap zoom: toggles between the default camera's native stop and the next longer
  /// stop (its 2× crop or the next camera), returning to the default from anywhere else.
  Future<void> toggleDoubleTapZoom() async {
    _isPinchGestureActive = false;
    _pinchStartFocalMm = null;
    final stops = _currentState.focalStops;
    final home = sessionDefaultFocalStop;
    final current = _currentState.activeLensRoute;
    if (stops.isEmpty || home == null) {
      return;
    }
    final homeIdx = stops.indexOf(home);
    final isAtHome = isExactFocalStopMatch(home, current);
    final LensRoute target;
    if (isAtHome && homeIdx >= 0 && homeIdx + 1 < stops.length) {
      target = stops[homeIdx + 1];
    } else {
      target = home;
    }
    if (isExactFocalStopMatch(target, current) &&
        _macroHandoffReturnFocalMm == null) {
      return;
    }
    _macroHandoffReturnFocalMm = null;
    _macroHandoffReturnCameraId = null;
    _macroHandoffExitDistanceM = null;
    _resetMacroHandoffGuards();
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));
    await routeLensLatestWins(target);
    _userPinnedNonDefaultLens = true;
    _userPinnedCustomZoom = !isExactFocalStopMatch(target, home);
  }

  /// Smoothly zooms the viewfinder from a mouse-wheel or trackpad scroll delta
  /// (`scrollDeltaDy < 0` zooms in, `scrollDeltaDy > 0` zooms out).
  Future<void> scrollViewfinderZoom(double scrollDeltaDy) async {
    if (!scrollDeltaDy.isFinite || scrollDeltaDy == 0.0) {
      return;
    }
    final scaleFactor = math.exp(
      -scrollDeltaDy * LayoutConstants.viewfinderWheelZoomSensitivity,
    );
    beginPinchZoom();
    updatePinchZoom(scaleFactor);
    endPinchZoom();
  }
}
