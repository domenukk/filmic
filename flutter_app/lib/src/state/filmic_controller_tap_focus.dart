part of 'filmic_controller.dart';

/// Tap-to-focus / spot-exposure hold, optical AF/AE reconvergence across lens
/// switches, live AF convergence sync, and gyro/gravity pan auto-release on
/// [FilmicStudioController].
extension FilmicStudioControllerTapFocusX on FilmicStudioController {
  Offset _clampNormalizedOffset(Offset point) =>
      Offset(point.dx.clamp(0.0, 1.0), point.dy.clamp(0.0, 1.0));

  void _clearAfLockTrackingState() {
    _afTapContinuousTransitionTimer?.cancel();
    _afTapContinuousTransitionTimer = null;
    _afLockedAt = null;
    _afLockedGravity = null;
    _afLockedDistanceM = null;
    _afLockedPeakSharpness = null;
    _accumulatedGyroPanAngleDeg = 0.0;
    _lastGyroSampleAt = null;
  }

  /// Hands a converged tap focus over to continuous autofocus at the tapped region, but only
  /// while subject tracking is on and supported by the active autofocus sensor.
  ///
  /// With tracking off (or on fixed-focus lenses), a tap is hold-until-reframe: only a large
  /// camera pan or hardware scene change releases it back to default autofocus/auto-exposure.
  void _scheduleTapContinuousAfTransition({
    required int tapEpoch,
    required Offset reticleNorm,
    required SensorRegion fallbackRegion,
  }) {
    _afTapContinuousTransitionTimer?.cancel();
    _afTapContinuousTransitionTimer = null;
    if (!_currentState.canTapToFocus ||
        !_currentState.focusExposureHud.afTrackingMode.isEnabled) {
      return;
    }
    _afTapContinuousTransitionTimer = Timer(
      const Duration(milliseconds: LayoutConstants.afTapSingleShotHoldMs),
      () {
        _afTapContinuousTransitionTimer = null;
        if (_session == null ||
            tapEpoch != _focusTapEpoch ||
            !_currentState.isAutoFocus ||
            !_currentState.canTapToFocus ||
            !_currentState.focusExposureHud.afTrackingMode.isEnabled ||
            _currentState.focusExposureHud.aeAfLocked ||
            _isPinchGestureActive ||
            _currentState.focusExposureHud.focusReticleNormalized !=
                reticleNorm) {
          return;
        }
        final activeRegion =
            _currentState.focusExposureHud.lastMappedSensorRegion ??
            fallbackRegion;
        unawaited(
          _cameraService.setFocusMeteringPoint(
            normX: activeRegion.normX,
            normY: activeRegion.normY,
            sensorLeft: activeRegion.left,
            sensorTop: activeRegion.top,
            sensorRight: activeRegion.right,
            sensorBottom: activeRegion.bottom,
            continuousTracking: true,
          ),
        );
      },
    );
  }

  /// Schedules focus (or spot-AE on fixed-focus lenses) re-acquisition at the active tap
  /// reticle once an optical lens switch, pinch-zoom gesture, or scene transition settles.
  void _scheduleOpticalAfReconvergence({required int routeEpoch}) {
    final hud = _currentState.focusExposureHud;
    final reticleNorm = hud.focusReticleNormalized;
    if (!_currentState.isAutoFocus ||
        hud.aeAfLocked ||
        reticleNorm == null ||
        _isPinchGestureActive) {
      return;
    }
    final tapEpoch = _focusTapEpoch;
    _afTapContinuousTransitionTimer?.cancel();
    _afTapContinuousTransitionTimer = Timer(
      const Duration(
        milliseconds: LayoutConstants.lensCropTransitionDurationMs,
      ),
      () async {
        _afTapContinuousTransitionTimer = null;
        if (_session == null ||
            routeEpoch != _lensRouteCallEpoch ||
            tapEpoch != _focusTapEpoch ||
            !_currentState.isAutoFocus ||
            _currentState.focusExposureHud.aeAfLocked ||
            _isPinchGestureActive ||
            _currentState.focusExposureHud.focusReticleNormalized !=
                reticleNorm) {
          return;
        }
        if (!_currentState.canTapFocusOrMeter) {
          _tapSoftwareSpotMeterAt(
            clampedOffset: reticleNorm,
            tapEpoch: tapEpoch,
          );
          return;
        }
        final region = _mapNormalizedPointToSensorRegion(reticleNorm);
        if (!_currentState.canTapToFocus) {
          _afLockedAt = _clockNow();
          _afLockedGravity = _lastGravityReading ?? _lastAccelSample;
          _setState(
            _currentState.copyWith(
              focusExposureHud: _currentState.focusExposureHud.copyWith(
                afLocked: false,
                afFailed: false,
                spotMeterOnly: true,
                hardwareAfState: HardwareAfState.inactive,
                clearHalFocusDistance: true,
                clearTrackedSubject: true,
                clearTrackingAnchor: true,
                lastMappedSensorRegion: region,
              ),
            ),
          );
          await _cameraService.setFocusMeteringPoint(
            normX: region.normX,
            normY: region.normY,
            sensorLeft: region.left,
            sensorTop: region.top,
            sensorRight: region.right,
            sensorBottom: region.bottom,
          );
          return;
        }
        final converged = await _cameraService.setFocusMeteringPoint(
          normX: region.normX,
          normY: region.normY,
          sensorLeft: region.left,
          sensorTop: region.top,
          sensorRight: region.right,
          sensorBottom: region.bottom,
        );
        if (_session == null ||
            routeEpoch != _lensRouteCallEpoch ||
            tapEpoch != _focusTapEpoch ||
            !_currentState.isAutoFocus ||
            _currentState.focusExposureHud.aeAfLocked ||
            _isPinchGestureActive ||
            _currentState.focusExposureHud.focusReticleNormalized !=
                reticleNorm) {
          return;
        }
        final isCalibrationBench =
            _currentState.feedSourceMode ==
            CameraFeedSourceMode.calibrationBench;
        final hasLiveStreamingHardware =
            !isCalibrationBench && _cameraService.isLiveCameraStreaming;
        final focusConverged =
            (!hasLiveStreamingHardware || converged) &&
            !_currentState.focusExposureHud.hardwareAfState.isFailedOrUnfocused;
        if (focusConverged) {
          _afLockedAt = _clockNow();
          _afLockedGravity = _lastGravityReading ?? _lastAccelSample;
          _afLockedDistanceM = _currentState.focusDistanceM;
          _afLockedPeakSharpness =
              _lastSharpness >= LayoutConstants.afMinTrackableSharpness
              ? _lastSharpness
              : null;
          _setState(
            _currentState.copyWith(
              focusExposureHud: _currentState.focusExposureHud.copyWith(
                afLocked: true,
                afFailed: false,
                spotMeterOnly: false,
                hardwareAfState: HardwareAfState.focusedLocked,
                lastMappedSensorRegion: region,
              ),
            ),
          );
          if (hasLiveStreamingHardware) {
            _scheduleTapContinuousAfTransition(
              tapEpoch: tapEpoch,
              reticleNorm: reticleNorm,
              fallbackRegion: region,
            );
          }
        } else {
          _setState(
            _currentState.copyWith(
              focusExposureHud: _currentState.focusExposureHud.copyWith(
                afLocked: false,
                afFailed: true,
                spotMeterOnly: false,
                hardwareAfState: HardwareAfState.notFocusedLocked,
                lastMappedSensorRegion: region,
              ),
            ),
          );
        }
      },
    );
  }

  FocusExposureHudState _syncLiveAfConvergenceState({
    required CapturedRgbCameraFrame cameraFrame,
    required FocusExposureHudState hud,
    required double nextFocusDistanceM,
    required bool focusChangedMeaningfully,
  }) {
    if (hud.spotMeterOnly || !_currentState.canTapToFocus) {
      return hud.afLocked ||
              hud.afFailed ||
              hud.hardwareAfState != HardwareAfState.inactive
          ? hud.copyWith(
              afLocked: false,
              afFailed: false,
              hardwareAfState: HardwareAfState.inactive,
            )
          : hud;
    }
    var nextHud = hud;
    final hwState = cameraFrame.hardwareAfState;
    if (hwState != HardwareAfState.inactive) {
      if (hwState.isScanning) {
        return nextHud.copyWith(
          afLocked: false,
          afFailed: false,
          hardwareAfState: hwState,
        );
      }
      if (hwState.isFailedOrUnfocused) {
        return nextHud.copyWith(
          afLocked: false,
          afFailed: true,
          hardwareAfState: hwState,
        );
      }
      if (hwState.isFocused) {
        if (nextHud.focusReticleNormalized != null) {
          _afLockedDistanceM = nextFocusDistanceM;
          if (_lastSharpness >= LayoutConstants.afMinTrackableSharpness) {
            _afLockedPeakSharpness = _lastSharpness;
          }
          _afLockedAt ??= _clockNow();
          return nextHud.copyWith(
            afLocked: true,
            afFailed: false,
            hardwareAfState: hwState,
          );
        }
        return nextHud.copyWith(afFailed: false, hardwareAfState: hwState);
      }
    }

    if (nextHud.focusReticleNormalized == null) {
      return nextHud;
    }

    final sensorDiopters = cameraFrame.sensorFocusDistanceDiopters;
    if (sensorDiopters != null && sensorDiopters >= 0.0) {
      final lockedM = _afLockedDistanceM;
      if (lockedM != null && lockedM > 0.0) {
        final deltaM = (nextFocusDistanceM - lockedM).abs();
        final relShift = deltaM / lockedM;
        final shiftedFromLock =
            deltaM >= LayoutConstants.afLockDefocusMinDeltaM &&
            relShift >= LayoutConstants.afLockDefocusDistanceRelativeThreshold;
        if (shiftedFromLock) {
          if (focusChangedMeaningfully) {
            nextHud = nextHud.copyWith(
              afLocked: false,
              afFailed: false,
              hardwareAfState: HardwareAfState.passiveScan,
            );
          } else {
            _afLockedDistanceM = nextFocusDistanceM;
            nextHud = nextHud.copyWith(
              afLocked: true,
              afFailed: false,
              hardwareAfState: HardwareAfState.passiveFocused,
            );
          }
        }
      } else if (nextHud.afLocked) {
        _afLockedDistanceM = nextFocusDistanceM;
      }
    }

    final reticle = nextHud.focusReticleNormalized!;
    final reticleInCentralSharpnessPatch =
        reticle.dx >= centralSharpnessPatchMinNorm &&
        reticle.dx <= centralSharpnessPatchMaxNorm &&
        reticle.dy >= centralSharpnessPatchMinNorm &&
        reticle.dy <= centralSharpnessPatchMaxNorm;
    if (_lastSharpness > 0.0 && reticleInCentralSharpnessPatch) {
      final peak = _afLockedPeakSharpness;
      if (peak != null && peak >= LayoutConstants.afMinTrackableSharpness) {
        if (_lastSharpness <
            peak * LayoutConstants.afSharpnessDefocusDropRatio) {
          nextHud = nextHud.copyWith(
            afLocked: false,
            afFailed: false,
            hardwareAfState: HardwareAfState.passiveScan,
          );
        } else if (!nextHud.afLocked &&
            !nextHud.afFailed &&
            _lastSharpness >= peak * LayoutConstants.afSharpnessRelockRatio) {
          nextHud = nextHud.copyWith(
            afLocked: true,
            afFailed: false,
            hardwareAfState: HardwareAfState.passiveFocused,
          );
        } else if (_lastSharpness > peak) {
          _afLockedPeakSharpness = _lastSharpness;
        }
      } else if (nextHud.afLocked &&
          _lastSharpness >= LayoutConstants.afMinTrackableSharpness) {
        _afLockedPeakSharpness = _lastSharpness;
      }
    }

    return nextHud;
  }

  void _evaluateAfPanReleaseOnGravity(GravityVector filtered, DateTime now) {
    final hud = _currentState.focusExposureHud;
    if (!_currentState.isAutoFocus ||
        hud.aeAfLocked ||
        hud.focusReticleNormalized == null) {
      return;
    }
    if ((hud.afLocked || hud.spotMeterOnly) && _afLockedGravity == null) {
      _afLockedGravity = filtered;
      _afLockedAt ??= now;
      return;
    }
    final lockedGravity = _afLockedGravity;
    final lockedAt = _afLockedAt;
    if (lockedGravity == null ||
        lockedAt == null ||
        now.difference(lockedAt).inMilliseconds <
            LayoutConstants.afPanReleaseGracePeriodMs) {
      return;
    }
    final magA = math.sqrt(
      filtered.x * filtered.x +
          filtered.y * filtered.y +
          filtered.z * filtered.z,
    );
    final magB = math.sqrt(
      lockedGravity.x * lockedGravity.x +
          lockedGravity.y * lockedGravity.y +
          lockedGravity.z * lockedGravity.z,
    );
    if (magA < LayoutConstants.accelMinMagnitudeG ||
        magB < LayoutConstants.accelMinMagnitudeG) {
      return;
    }
    final dot =
        (filtered.x * lockedGravity.x +
            filtered.y * lockedGravity.y +
            filtered.z * lockedGravity.z) /
        (magA * magB);
    final panAngleDeg =
        math.acos(dot.clamp(-1.0, 1.0)) * LayoutConstants.radiansToDegrees;
    if (panAngleDeg >= LayoutConstants.afPanReleaseAngleDeg) {
      _clearAfLockTrackingState();
      unawaited(clearTapFocusReticle());
    }
  }

  /// Maps a normalized viewfinder tap (`[0.0, 1.0]`) to sensor active-array
  /// coordinates via Rust `mapViewPointToSensor`, invokes `_cameraService.setFocusMeteringPoint`,
  /// triggers [HapticPattern.afLock] on convergence, and places the focus+meter reticle (`S5`).
  ///
  /// On fixed-focus cameras with AE metering regions (`!canTapToFocus && canTapToMeterExposure`),
  /// meters and holds spot auto-exposure with an honest `'AE'` reticle without triggering AF.
  /// On cameras without hardware AF or AE regions, falls back to Rust Zone V software spot metering.
  Future<void> tapFocusAndMeterAt(
    Offset normalizedPoint, {
    Size? viewportSize,
  }) async {
    final tapEpoch = ++_focusTapEpoch;
    _pendingLiveFrameSceneChanged = false;
    _pendingLiveFrameSceneChangeTapEpoch =
        FilmicStudioController._invalidFocusTapEpoch;
    _clearAfLockTrackingState();
    if (viewportSize != null &&
        viewportSize.width > 0.0 &&
        viewportSize.height > 0.0) {
      _lastViewfinderViewportSize = viewportSize;
    }
    final clampedOffset = _clampNormalizedOffset(normalizedPoint);
    if (!_currentState.canTapFocusOrMeter) {
      _tapSoftwareSpotMeterAt(clampedOffset: clampedOffset, tapEpoch: tapEpoch);
      return;
    }
    final wasAeAfLocked = _currentState.focusExposureHud.aeAfLocked;
    final caps = _currentState.hardwareCapabilities;
    final region = _mapNormalizedPointToSensorRegion(
      clampedOffset,
      viewportSize: viewportSize,
    );
    if (!_currentState.canTapToFocus) {
      _isSubjectTrackerLatched = false;
      _bridge.resetAfSubjectTracker();
      _afLockedAt = _clockNow();
      _afLockedGravity = _lastGravityReading ?? _lastAccelSample;
      _setState(
        _currentState.copyWith(
          isAutoFocus: true,
          focusExposureHud: _currentState.focusExposureHud.copyWith(
            focusReticleNormalized: clampedOffset,
            loupeCenterNormalized: clampedOffset,
            focusTapSequence: tapEpoch,
            afLocked: false,
            afFailed: false,
            aeAfLocked: false,
            spotMeterOnly: true,
            hardwareAfState: HardwareAfState.inactive,
            isMfDialActive: false,
            activeLoupe: FocusLoupeMagnification.off,
            clearHalFocusDistance: true,
            lastMappedSensorRegion: region,
            clearTrackedSubject: true,
            clearTrackingAnchor: true,
          ),
        ),
      );
      if (wasAeAfLocked) {
        await _cameraService.setAeAfLock(locked: false);
        if (_session == null || tapEpoch != _focusTapEpoch) {
          return;
        }
      }
      final metered = await _cameraService.setFocusMeteringPoint(
        normX: region.normX,
        normY: region.normY,
        sensorLeft: region.left,
        sensorTop: region.top,
        sensorRight: region.right,
        sensorBottom: region.bottom,
      );
      if (metered &&
          tapEpoch == _focusTapEpoch &&
          _currentState.focusExposureHud.focusReticleNormalized ==
              clampedOffset) {
        unawaited(
          FilmicHapticService.instance.trigger(HapticPattern.dialDetent),
        );
      }
      return;
    }

    final isCalibrationBench =
        _currentState.feedSourceMode == CameraFeedSourceMode.calibrationBench;
    final focusScale = isCalibrationBench
        ? FocusScaleMode.metric
        : FocusScaleMode.fromCalibration(caps.focusDistanceCalibration);
    final benchCrop =
        (_currentState.activeLensRoute?.cropFactor ??
                LayoutConstants.unscaledCropFactor)
            .clamp(
              LayoutConstants.unscaledCropFactor,
              maxMeteringCropFactorClamp,
            );
    final isFront = caps.lensFacing == CameraLensFacing.front;
    final unmirroredDx =
        FilmicStudioControllerAfAndManualExposureX._mirrorXForFrontRgb(
          clampedOffset.dx,
          isFront: isFront,
        );
    final benchScenePoint = Offset(
      (LayoutConstants.verticalCenterRatio +
              (unmirroredDx - LayoutConstants.verticalCenterRatio) / benchCrop)
          .clamp(0.0, 1.0),
      (LayoutConstants.verticalCenterRatio +
              (clampedOffset.dy - LayoutConstants.verticalCenterRatio) /
                  benchCrop)
          .clamp(0.0, 1.0),
    );
    final sensorDiopters = _lastLiveCameraFrame?.sensorFocusDistanceDiopters;
    final hasLiveHardwareDiopters =
        !isCalibrationBench && sensorDiopters != null && sensorDiopters >= 0.0;
    final nextFocusDistanceM = isCalibrationBench
        ? _sampleSyntheticSceneDepthMeters(benchScenePoint)
        : (hasLiveHardwareDiopters
              ? _currentState.focusDistanceM
              : _estimateLiveAnchorFocusDistanceMeters(clampedOffset));
    final knownHalDistanceM = (isCalibrationBench || hasLiveHardwareDiopters)
        ? nextFocusDistanceM
        : null;
    final updatedDof = _currentState.computeActiveSensorDofZone(
      _bridge,
      focusDistanceMOverride: nextFocusDistanceM,
    );
    final tracksObjects =
        _currentState.focusExposureHud.afTrackingMode.includesObjects;
    if (!tracksObjects) {
      _isSubjectTrackerLatched = false;
      _bridge.resetAfSubjectTracker();
    }
    _tapTargetsDetectedFace = _isScreenPointOnDetectedFace(
      clampedOffset,
      candidateFaceUpdate: _currentState.focusExposureHud.trackedSubject,
    );
    _setState(
      _currentState.copyWith(
        isAutoFocus: true,
        focusDistanceM: nextFocusDistanceM,
        focusExposureHud: _currentState.focusExposureHud.copyWith(
          focusReticleNormalized: clampedOffset,
          loupeCenterNormalized: clampedOffset,
          focusTapSequence: tapEpoch,
          afLocked: false,
          afFailed: false,
          aeAfLocked: false,
          spotMeterOnly: false,
          hardwareAfState: HardwareAfState.activeScan,
          isMfDialActive: false,
          activeLoupe: FocusLoupeMagnification.off,
          halFocusDistanceM: knownHalDistanceM,
          clearHalFocusDistance: knownHalDistanceM == null,
          dofZone: updatedDof,
          focusScale: focusScale,
          lastMappedSensorRegion: region,
          clearTrackedSubject: !tracksObjects && !_tapTargetsDetectedFace,
          trackingAnchorNormalized: tracksObjects ? clampedOffset : null,
          clearTrackingAnchor: !tracksObjects,
        ),
      ),
    );
    if (wasAeAfLocked) {
      await _cameraService.setAeAfLock(locked: false);
      if (_session == null || tapEpoch != _focusTapEpoch) {
        return;
      }
    }
    if (tracksObjects) {
      final latched = _tryLatchSubjectTrackerAtScreenPoint(
        clampedOffset,
        mode: _currentState.focusExposureHud.afTrackingMode,
      );
      if (latched != null && latched.trackingLocked) {
        await _applyAfTrackingUpdate(latched);
      }
    }
    _refreshViewfinder();
    final scanWatch = Stopwatch()..start();
    final converged = await _cameraService.setFocusMeteringPoint(
      normX: region.normX,
      normY: region.normY,
      sensorLeft: region.left,
      sensorTop: region.top,
      sensorRight: region.right,
      sensorBottom: region.bottom,
    );
    if (!_captureWorker.runsSynchronouslyInTests) {
      final remainingScanMs =
          LayoutConstants.afMinimumVisibleScanDurationMs -
          scanWatch.elapsedMilliseconds;
      if (remainingScanMs > 0) {
        await Future<void>.delayed(Duration(milliseconds: remainingScanMs));
      }
    }
    if (tapEpoch == _focusTapEpoch &&
        _currentState.focusExposureHud.focusReticleNormalized ==
            clampedOffset &&
        _currentState.isAutoFocus) {
      final hasLiveStreamingHardware =
          !isCalibrationBench && _cameraService.isLiveCameraStreaming;
      final focusConverged =
          (!hasLiveStreamingHardware || converged) &&
          !_currentState.focusExposureHud.hardwareAfState.isFailedOrUnfocused;
      if (focusConverged) {
        unawaited(FilmicHapticService.instance.trigger(HapticPattern.afLock));
        _afLockedAt = _clockNow();
        _afLockedGravity = _lastGravityReading ?? _lastAccelSample;
        _afLockedDistanceM = _currentState.focusDistanceM;
        _afLockedPeakSharpness =
            _lastSharpness >= LayoutConstants.afMinTrackableSharpness
            ? _lastSharpness
            : null;
        _setState(
          _currentState.copyWith(
            focusExposureHud: _currentState.focusExposureHud.copyWith(
              afLocked: true,
              afFailed: false,
              hardwareAfState: HardwareAfState.focusedLocked,
            ),
          ),
        );
        if (hasLiveStreamingHardware) {
          _scheduleTapContinuousAfTransition(
            tapEpoch: tapEpoch,
            reticleNorm: clampedOffset,
            fallbackRegion: region,
          );
        }
      } else {
        _setState(
          _currentState.copyWith(
            focusExposureHud: _currentState.focusExposureHud.copyWith(
              afLocked: false,
              afFailed: true,
              hardwareAfState: HardwareAfState.notFocusedLocked,
            ),
          ),
        );
      }
    }
    await _evaluateAfTrackingOnCurrentLiveFrame();
  }

  double _estimateLiveAnchorFocusDistanceMeters(Offset clampedOffset) {
    final sensorDiopters = _lastLiveCameraFrame?.sensorFocusDistanceDiopters;
    if (sensorDiopters != null && sensorDiopters >= 0.0) {
      return _currentState.focusDistanceM;
    }
    final decoded = _extractLiveRgbFrame();
    if (decoded == null) {
      return _currentState.focusDistanceM;
    }
    final update = _bridge.evaluateAfSubjectTracking(
      rgbBytes: decoded.rgbBytes,
      request: AfTrackingRequest(
        mode: AfTrackingMode.objectTracking,
        width: decoded.width,
        height: decoded.height,
        hardwareFaces:
            _lastLiveCameraFrame?.detectedFaces ?? const <HardwareFaceRect>[],
        hasAnchorPoint: true,
        anchorXNorm: clampedOffset.dx,
        anchorYNorm: clampedOffset.dy,
        hasPreviousTrack: false,
        prevCenterXNorm: clampedOffset.dx,
        prevCenterYNorm: clampedOffset.dy,
        prevWidthNorm: defaultAfTrackingBoxSpanNorm,
        prevHeightNorm: defaultAfTrackingBoxSpanNorm,
      ),
    );
    return update.estimatedFocusDistanceM;
  }

  double _sampleSyntheticSceneDepthMeters(Offset normalizedPoint) =>
      sampleSyntheticSceneDepthMeters(
        _currentState.scenePreset,
        normalizedPoint,
      );
}
