part of '../camera_feed_web.dart';

/// W3C `MediaStreamTrack` focus, metering, exposure, bounded-AE, zoom, flash,
/// and still-capture controls for [PlatformWebCameraController].
extension PlatformWebCameraControlsX on PlatformWebCameraController {
  Future<bool> _onActiveTrack(
    Future<bool> Function(web.MediaStreamTrack? track) action,
  ) =>
      _driverOverride != null
          ? Future<bool>.value(true)
          : action(_activeVideoTrack());

  void _disarmWebAfAssistPulse() {
    final hadTimer = _afAssistPulseTimer != null;
    _afAssistPulseTimer?.cancel();
    _afAssistPulseTimer = null;
    if (hadTimer &&
        _flashMode != FlashMode.torch &&
        _capabilities.supportsTorch) {
      unawaited(
        _constraintsService.setTorch(_activeVideoTrack(), enabled: false),
      );
    }
  }

  Future<void> _pulseWebAfAssistIfEligible(web.MediaStreamTrack? track) async {
    final eligible = !_videoRecorderService.isRecording &&
        _afAssistLight.isEnabled &&
        _flashMode != FlashMode.torch &&
        _capabilities.supportsTorch;
    if (!eligible || track == null) return;
    _afAssistPulseTimer?.cancel();
    await _constraintsService.setTorch(track, enabled: true);
    _afAssistPulseTimer = Timer(
      PlatformWebCameraController._afAssistPulseDuration,
      () {
        _afAssistPulseTimer = null;
        if (_flashMode != FlashMode.torch) {
          unawaited(
            _constraintsService.setTorch(_activeVideoTrack(), enabled: false),
          );
        }
      },
    );
  }

  /// Applies W3C Image Capture `pointsOfInterest` constraint on the active video track (`S5`).
  Future<bool> setFocusMeteringPoint({
    required double normX,
    required double normY,
    required int sensorLeft,
    required int sensorTop,
    required int sensorRight,
    required int sensorBottom,
    bool continuousTracking = false,
  }) =>
      _onActiveTrack((t) async {
        final clampedX = normX.clamp(
          WebCameraConstraintsService.minNormalizedCoord,
          WebCameraConstraintsService.maxNormalizedCoord,
        );
        final clampedY = normY.clamp(
          WebCameraConstraintsService.minNormalizedCoord,
          WebCameraConstraintsService.maxNormalizedCoord,
        );
        _pinnedTapFocusPoint = continuousTracking ? null : (clampedX, clampedY);
        if (!continuousTracking) {
          _aeAfExplicitlyLocked = false;
          _halfPressTransientLock = false;
          if (!_manualExposureActive) {
            _boundedAeTracker.resetTrackState();
          }
          await _pulseWebAfAssistIfEligible(t);
        }
        return _constraintsService.setFocusMeteringPoint(
          t,
          normX: clampedX,
          normY: clampedY,
          continuousTracking: continuousTracking,
          preserveManualExposure: _manualExposureActive,
        );
      });

  /// Applies W3C Image Capture `exposureCompensation` constraint (`S5`).
  Future<bool> setExposureBias(double evStops) =>
      _onActiveTrack((t) => _constraintsService.setExposureBias(t, evStops));

  /// Applies W3C Image Capture `focusMode`, `exposureMode`, and `whiteBalanceMode` lock (`S5`).
  Future<bool> setAeAfLock({required bool locked}) async {
    _aeAfExplicitlyLocked = locked;
    _halfPressTransientLock = false;
    if (!locked) {
      _pinnedTapFocusPoint = null;
    }
    if (_driverOverride != null) return true;
    final applied = await _constraintsService.setAeAfLock(
      _activeVideoTrack(),
      locked: locked,
      preserveManualExposure: _manualExposureActive,
      preserveManualWhiteBalance: _manualWhiteBalanceLocked,
    );
    if (!locked && !_manualExposureActive) {
      _boundedAeTracker.resetTrackState();
      if (_boundedAeTracker.limits.isActive) {
        return _applyWebAutoExposureLimits(_activeVideoTrack());
      }
    }
    return applied;
  }

  /// Applies standalone W3C Image Capture `whiteBalanceMode` lock without
  /// touching focus or exposure constraints.
  Future<bool> setWhiteBalanceLock({required bool locked}) async {
    _manualWhiteBalanceLocked = locked;
    if (_driverOverride != null) return true;
    final effectiveLocked = _aeAfExplicitlyLocked || _manualWhiteBalanceLocked;
    return _constraintsService.setWhiteBalanceLock(
      _activeVideoTrack(),
      locked: effectiveLocked,
    );
  }

  /// Applies W3C Image Capture `focusMode: 'manual'` and `focusDistance` constraint (`S5`).
  Future<bool> setManualFocus({required double focusDioptersOrNorm}) {
    _pinnedTapFocusPoint = null;
    if (focusDioptersOrNorm >= 0.0) {
      _disarmWebAfAssistPulse();
    }
    return _onActiveTrack(
      (t) => _constraintsService.setManualFocus(
        t,
        focusDioptersOrNorm: focusDioptersOrNorm,
      ),
    );
  }

  /// Applies W3C Image Capture manual `exposureTime` and `iso` constraints (`S5`).
  Future<bool> setManualExposure({
    required int exposureTimeNs,
    required int iso,
  }) async {
    _manualExposureActive = exposureTimeNs > 0 && iso > 0;
    if (_driverOverride != null) return true;
    final track = _activeVideoTrack();
    if (_manualExposureActive) {
      _boundedAeTracker.resetTrackState();
      return _constraintsService.setManualExposure(
        track,
        exposureTimeNs: exposureTimeNs,
        iso: iso,
      );
    }
    _boundedAeTracker.resetTrackState();
    final restored = await _constraintsService.setManualExposure(
      track,
      exposureTimeNs: exposureTimeNs,
      iso: iso,
    );
    if (_boundedAeTracker.limits.isActive) {
      return _applyWebAutoExposureLimits(track);
    }
    return restored;
  }

  /// Configures auto-exposure guardrails (`Min/Max Shutter`, `1/f`, `Min/Max ISO`) on web (`S31.2`).
  Future<bool> setAutoExposureLimits({
    required int minExposureTimeNs,
    required int maxExposureTimeNs,
    required int minIso,
    required int maxIso,
    double slowestShutterSeconds = 0.0,
    double fastestShutterSeconds = 0.0,
    bool enforceReciprocalShutter = false,
    double reciprocalSafetyFactor = 1.0,
    double effectiveFocalLengthMm = 0.0,
  }) async {
    _boundedAeTracker.configureLimits(
      minExposureTimeNs: minExposureTimeNs,
      maxExposureTimeNs: maxExposureTimeNs,
      minIso: minIso,
      maxIso: maxIso,
      slowestShutterSeconds: slowestShutterSeconds,
      fastestShutterSeconds: fastestShutterSeconds,
      enforceReciprocalShutter: enforceReciprocalShutter,
      reciprocalSafetyFactor: reciprocalSafetyFactor,
      effectiveFocalLengthMm: effectiveFocalLengthMm,
    );
    if (_driverOverride != null || _manualExposureActive) return true;
    return _applyWebAutoExposureLimits(_activeVideoTrack());
  }

  Future<bool> _restoreContinuousWebExposure(web.MediaStreamTrack track) =>
      _constraintsService.restoreContinuousExposure(track);

  Future<bool> _applyWebAutoExposureLimits(web.MediaStreamTrack? track) =>
      _constraintsService.reconcileBoundedTrackLimits(
        track,
        tracker: _boundedAeTracker,
        defaultExposureNs:
            PlatformWebCameraController._defaultWebMeteredExposureNs,
        defaultIso: PlatformWebCameraController._defaultWebMeteredIso,
        restoreContinuous: _restoreContinuousWebExposure,
      );

  /// Feeds a live ungraded preview luma sample (`[0.0, 255.0]`) into `_boundedAeTracker` (`S31.2`).
  Future<bool> sampleWebPreviewLuma(double meanLumaY) =>
      (_driverOverride != null ||
              !_streaming ||
              _manualExposureActive ||
              _aeAfExplicitlyLocked ||
              _pinnedTapFocusPoint != null)
          ? Future<bool>.value(false)
          : _constraintsService.sampleBoundedTrackLuma(
              _activeVideoTrack(),
              tracker: _boundedAeTracker,
              meanLumaY: meanLumaY,
              expRange: _capabilities.exposureTimeRangeNs,
              isoRange: _capabilities.isoRange,
              defaultExposureNs:
                  PlatformWebCameraController._defaultWebMeteredExposureNs,
              defaultIso: PlatformWebCameraController._defaultWebMeteredIso,
              restoreContinuous: _restoreContinuousWebExposure,
            );

  /// Half-presses the shutter on web by pulsing AF-assist (if enabled) and triggering AF lock (`S6`).
  Future<bool> prepareShutterHalfPress() async => switch (_driverOverride) {
        final ZslTextureCameraDriver zsl => zsl.prepareShutterHalfPress(),
        final HardwareCameraDriver _ => Future<bool>.value(true),
        null => () async {
            final track = _activeVideoTrack();
            await _pulseWebAfAssistIfEligible(track);
            if (_aeAfExplicitlyLocked) return true;
            if (!_capabilities.supportsAeLock &&
                !_capabilities.supportsAfLock) {
              debugPrint(
                '[PlatformWebCameraController] prepareShutterHalfPress skipped: track lacks AE/AF lock capability',
              );
              return false;
            }
            _halfPressTransientLock = true;
            return _constraintsService.setAeAfLock(
              track,
              locked: true,
              preserveManualExposure: _manualExposureActive,
            );
          }(),
      };

  /// Cancels an aborted shutter half-press AF/AE/AWB lock on web (`AF-15`).
  Future<bool> cancelShutterHalfPress() async {
    _disarmWebAfAssistPulse();
    if (_driverOverride != null) {
      return true;
    }
    if (!_halfPressTransientLock) {
      return false;
    }
    _halfPressTransientLock = false;
    if (_aeAfExplicitlyLocked) {
      return true;
    }
    final track = _activeVideoTrack();
    if (track == null) {
      return true;
    }
    if (!_manualExposureActive && _pinnedTapFocusPoint == null) {
      await (_boundedAeTracker.limits.isActive
          ? _applyWebAutoExposureLimits(track)
          : _restoreContinuousWebExposure(track));
    }
    if (!_manualWhiteBalanceLocked) {
      await _constraintsService.restoreContinuousWhiteBalance(track);
    }
    if (_pinnedTapFocusPoint == null) {
      await _constraintsService.setAutoFocus(track);
    }
    return true;
  }

  /// Releases the shutter on web (`S6`).
  Future<CapturedPhotoBatch?> releaseShutterFromZslRing(
    HardwareCaptureRequest request,
  ) =>
      switch (_driverOverride) {
        final ZslTextureCameraDriver zsl =>
          zsl.releaseShutterFromZslRing(request),
        _ => captureStillPhoto(request),
      };

  /// Broadcasts an externally provided RGB preview frame to active subscribers
  /// and samples ungraded luma via Rust [computeLiveScopes] for bounded-AE recovery.
  void notifyDesktopFrameAvailable(CapturedRgbCameraFrame frame) {
    if (_streaming && !_previewFrames.isClosed) _previewFrames.add(frame);
    if (_streaming &&
        !_manualExposureActive &&
        frame.width > 0 &&
        frame.height > 0 &&
        frame.rgbBytes.isNotEmpty &&
        RustLib.instance.initialized) {
      try {
        final scopes = computeLiveScopes(
          rgbBytes: frame.rgbBytes,
          width: frame.width,
          height: frame.height,
          awbAlgorithm: AwbAlgorithm.grayWorld,
        );
        unawaited(
          sampleWebPreviewLuma(
            scopes.meanLumaIre * PlatformWebCameraController._lumaYPerIre,
          ),
        );
      } on Object catch (err, st) {
        debugPrint(
          '[PlatformWebCameraController] notifyDesktopFrameAvailable luma error: $err\n$st',
        );
      }
    }
  }

  CapturedRgbCameraFrame? grabCurrentRgbFrame() {
    final override = _driverOverride;
    if (override != null) return override.grabCurrentRgbFrame();
    if (!_streaming) return null;
    final track = _activeVideoTrack();
    final frame = _photoCaptureService.grabCurrentRgbFrame(
      video: _videoElement,
      canvas: _canvasElement,
      ctx: _ctx2d,
      currentWidth: _width,
      currentHeight: _height,
      cropFactor: 1.0,
      sensorFocusDistanceDiopters:
          _constraintsService.readTrackFocusDistanceDiopters(track),
    );
    if (frame != null && (_width != frame.width || _height != frame.height)) {
      _width = frame.width;
      _height = frame.height;
    }
    return frame;
  }

  /// Takes a high-resolution JPEG or 16-bit Bayer RAW DNG with `ImageCapture.takePhoto` or immediate video frame capture.
  Future<HardwareCameraPhotoPayload?> captureStillPhoto(
    HardwareCaptureRequest request,
  ) async {
    final override = _driverOverride;
    if (override != null) return override.captureStillPhoto(request);
    final pendingOpen = _activeStreamOpenFuture;
    if (pendingOpen != null) await pendingOpen;
    final priorStill = _activeStillCaptureFuture;
    if (priorStill != null) await priorStill;
    final completer = Completer<void>();
    _activeStillCaptureFuture = completer.future;
    try {
      if (!request.flashMode.isContinuousTorch) _disarmWebAfAssistPulse();
      final track = _activeVideoTrack();
      if (request.enforceBoundedExposure &&
          !_manualExposureActive &&
          !_boundedAeTracker.isBoundedActive &&
          track != null) {
        await _constraintsService.applyBoundedStillCaptureClamp(
          track,
          tracker: _boundedAeTracker,
          exposureTimeNs: (request.shutterSpeedS *
                  PlatformWebCameraController._nanosecondsPerSecond)
              .round(),
          iso: request.iso,
          defaultExposureNs:
              PlatformWebCameraController._defaultWebMeteredExposureNs,
          defaultIso: PlatformWebCameraController._defaultWebMeteredIso,
        );
      }
      return await _photoCaptureService.captureStill(
        track: track,
        maxPhotoSize: _maxPhotoSize,
        video: _videoElement,
        isStreaming: _streaming,
        fallbackWidth: _width,
        fallbackHeight: _height,
        request: request,
        lensFacingOverride: _capabilities.lensFacing,
      );
    } finally {
      if (_halfPressTransientLock && !_aeAfExplicitlyLocked) {
        _halfPressTransientLock = false;
        final track = _activeVideoTrack();
        if (track != null && !_manualExposureActive) {
          unawaited(
            _boundedAeTracker.limits.isActive
                ? _applyWebAutoExposureLimits(track)
                : _restoreContinuousWebExposure(track),
          );
        }
        if (track != null && _pinnedTapFocusPoint == null) {
          unawaited(_constraintsService.setAutoFocus(track));
        }
      }
      if (identical(_activeStillCaptureFuture, completer.future)) {
        _activeStillCaptureFuture = null;
      }
      if (!completer.isCompleted) completer.complete();
    }
  }

  Future<bool> setFocusDistance(double distanceM) {
    _pinnedTapFocusPoint = null;
    return _onActiveTrack(
      (t) => _constraintsService.setFocusDistance(t, distanceM),
    );
  }

  Future<bool> setAutoFocus() {
    _pinnedTapFocusPoint = null;
    return _onActiveTrack(_constraintsService.setAutoFocus);
  }

  Future<bool> setFocusPoint({required double x, required double y}) =>
      setFocusMeteringPoint(
        normX: x,
        normY: y,
        sensorLeft: PlatformWebCameraController._defaultSensorMinBound,
        sensorTop: PlatformWebCameraController._defaultSensorMinBound,
        sensorRight: PlatformWebCameraController._defaultSensorMinBound,
        sensorBottom: PlatformWebCameraController._defaultSensorMinBound,
      );

  /// No-op on web where `WebGpuViewfinder` applies `cropScale` directly on the GPU
  /// and `developEncodedPhotoCropped` applies `cropFactor` once on still capture (`A1`).
  Future<bool> setZoomFactor(double factor) =>
      Future<bool>.value(factor.isFinite && factor > 0.0);

  Future<bool> setFlashConfiguration({
    required FlashMode flashMode,
    required AfAssistLightMode afAssistLight,
  }) async {
    _flashMode = flashMode;
    _afAssistLight = afAssistLight;
    _afAssistPulseTimer?.cancel();
    _afAssistPulseTimer = null;
    if (_driverOverride != null || !_capabilities.supportsTorch) {
      return false;
    }
    return _constraintsService.setTorch(
      _activeVideoTrack(),
      enabled: flashMode == FlashMode.torch,
    );
  }
}
