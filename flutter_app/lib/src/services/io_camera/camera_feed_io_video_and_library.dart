part of '../camera_feed_io.dart';

final Expando<bool> _videoPreviewControlsActive =
    Expando<bool>('videoPreviewControlsActive');

/// Log & SDR video preview mode switching, hardware focus/exposure/optics channel
/// dispatch, ZSL/still photo capture, and flash controls for
/// [PlatformWebCameraController].
extension PlatformWebCameraIoVideoAndLibraryX on PlatformWebCameraController {
  /// Syncs the native camera session with video mode (`S7`, `S7b`):
  /// - Switches iOS Apple Log video format when [record10BitLog] changes.
  /// - When [inVideoMode] is supplied, also syncs live preview FPS, OIS/EIS
  ///   [videoStabilizationMode], and optional [exposureTimeNs] /
  ///   [lock180ShutterAngle] across both iOS and Android (including SDR video
  ///   mode) before Record starts, and clears them on exit to photo mode.
  Future<bool> configureVideoMode({
    required bool record10BitLog,
    required int width,
    required int height,
    required int fps,
    bool? inVideoMode,
    VideoStabilizationMode? videoStabilizationMode,
    int? exposureTimeNs,
    bool lock180ShutterAngle = false,
  }) async {
    if (_driverOverride != null || !_streaming) {
      _videoPreviewControlsActive[this] = false;
      return false;
    }
    final isIos = _platform == HostCameraPlatform.ios;
    final isAndroid = _platform == HostCameraPlatform.android;
    if (!isIos && !isAndroid) {
      return false;
    }
    final hadVideoControls = _videoPreviewControlsActive[this] ?? false;
    if (inVideoMode == null) {
      if (!isIos ||
          (!record10BitLog && !_videoModeIsLog && !hadVideoControls)) {
        return false;
      }
    } else if (!inVideoMode &&
        !record10BitLog &&
        !_videoModeIsLog &&
        !hadVideoControls) {
      return false;
    }
    final leavingVideo = inVideoMode == false && !record10BitLog;
    try {
      final result = await _invokeRaw(
        HardwareCameraMethod.configureVideoMode,
        encodeConfigureVideoMode(
          record10BitLog: record10BitLog,
          width: width,
          height: height,
          fps: fps,
          videoStabilizationMode: leavingVideo ? null : videoStabilizationMode,
          exposureTimeNs: leavingVideo ? null : exposureTimeNs,
          lock180ShutterAngle: leavingVideo ? false : lock180ShutterAngle,
        ),
      ).timeout(PlatformWebCameraController._nativeChannelCallTimeout);
      if (result is bool) {
        if (result) {
          _videoModeIsLog = record10BitLog;
          _videoPreviewControlsActive[this] = inVideoMode ?? record10BitLog;
        }
        return result;
      }
      if (result is! Map<Object?, Object?>) {
        throw HardwareCameraProtocolException(
          '${HardwareCameraMethod.configureVideoMode.wire}: expected map, got ${result.runtimeType}',
        );
      }
      _capabilities = decodeCapabilities(result);
      _videoModeIsLog = record10BitLog;
      _videoPreviewControlsActive[this] = inVideoMode ?? record10BitLog;
      return true;
    } on Object catch (err, st) {
      debugPrint(
        'PlatformWebCameraController: configureVideoMode failed: $err\n$st',
      );
      return false;
    }
  }

  Future<bool> _dispatchControl({
    required HardwareCameraMethod method,
    required Map<String, Object?> arguments,
    required Future<bool> Function(WindowsCameraDevice win) onWindows,
    required Future<bool> Function(LinuxV4l2Camera linux) onLinux,
  }) async {
    if (_driverOverride != null) return true;
    if (_usesNativeChannel) {
      return _invokeBool(method, arguments);
    }
    final winCamera = _windowsCamera;
    if (winCamera != null) return onWindows(winCamera);
    final linuxCamera = _activeOrDiscoveredLinuxCamera;
    if (linuxCamera != null) return onLinux(linuxCamera);
    return false;
  }

  /// Sets the focus and metering region on the active camera sensor (`S5`).
  Future<bool> setFocusMeteringPoint({
    required double normX,
    required double normY,
    required int sensorLeft,
    required int sensorTop,
    required int sensorRight,
    required int sensorBottom,
    bool continuousTracking = false,
  }) =>
      _dispatchControl(
        method: HardwareCameraMethod.setFocusMeteringPoint,
        arguments: encodeFocusMeteringPoint(
          normX: normX,
          normY: normY,
          sensorLeft: sensorLeft,
          sensorTop: sensorTop,
          sensorRight: sensorRight,
          sensorBottom: sensorBottom,
          continuousTracking: continuousTracking,
        ),
        onWindows: (win) => win.setFocusMeteringPoint(
          normX: normX,
          normY: normY,
          continuousTracking: continuousTracking,
        ),
        onLinux: (linux) => linux.setFocusMeteringPoint(
          normX: normX,
          normY: normY,
          continuousTracking: continuousTracking,
        ),
      );

  /// Sets auto-exposure compensation bias in EV stops (`S5`).
  Future<bool> setExposureBias(double evStops) => _dispatchControl(
        method: HardwareCameraMethod.setExposureBias,
        arguments: encodeExposureBias(evStops),
        onWindows: (win) => win.setExposureBias(evStops),
        onLinux: (linux) => linux.setExposureBias(evStops),
      );

  /// Locks or unlocks auto-exposure and autofocus (`S5`).
  Future<bool> setAeAfLock({required bool locked}) => _dispatchControl(
        method: HardwareCameraMethod.setAeAfLock,
        arguments: encodeAeAfLock(locked: locked),
        onWindows: (win) => win.setAeAfLock(locked: locked),
        onLinux: (linux) => linux.setAeAfLock(locked: locked),
      );

  /// Locks or unlocks hardware ISP auto white balance without disturbing AE/AF.
  Future<bool> setWhiteBalanceLock({required bool locked}) => _dispatchControl(
        method: HardwareCameraMethod.setWhiteBalanceLock,
        arguments: buildSetWhiteBalanceLockArgs(locked: locked),
        onWindows: (win) => win.setWhiteBalanceLock(locked: locked),
        onLinux: (linux) => linux.setWhiteBalanceLock(locked: locked),
      );

  /// Switches to manual focus and sets focus distance in diopters or normalized lens position (`S5`).
  Future<bool> setManualFocus({required double focusDioptersOrNorm}) =>
      _dispatchControl(
        method: HardwareCameraMethod.setManualFocus,
        arguments: encodeManualFocus(focusDioptersOrNorm: focusDioptersOrNorm),
        onWindows: (win) => win.setManualFocus(focusDioptersOrNorm),
        onLinux: (linux) => linux.setManualFocus(focusDioptersOrNorm),
      );

  /// Switches to manual exposure and sets sensor exposure time (ns) and ISO sensitivity (`S5`).
  Future<bool> setManualExposure({
    required int exposureTimeNs,
    required int iso,
  }) =>
      _dispatchControl(
        method: HardwareCameraMethod.setManualExposure,
        arguments:
            encodeManualExposure(exposureTimeNs: exposureTimeNs, iso: iso),
        onWindows: (win) => win.setManualExposure(
          exposureTimeNs: exposureTimeNs,
          iso: iso,
        ),
        onLinux: (linux) => linux.setManualExposure(
          exposureTimeNs: exposureTimeNs,
          iso: iso,
        ),
      );

  /// Configures hardware auto-exposure guardrails (`Min/Max Shutter`, `1/f`, `Min/Max ISO`) on the live session.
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
  }) =>
      _dispatchControl(
        method: HardwareCameraMethod.setAutoExposureLimits,
        arguments: encodeAutoExposureLimits(
          minExposureTimeNs: minExposureTimeNs,
          maxExposureTimeNs: maxExposureTimeNs,
          minIso: minIso,
          maxIso: maxIso,
          slowestShutterSeconds: slowestShutterSeconds,
          fastestShutterSeconds: fastestShutterSeconds,
          enforceReciprocalShutter: enforceReciprocalShutter,
          reciprocalSafetyFactor: reciprocalSafetyFactor,
          effectiveFocalLengthMm: effectiveFocalLengthMm,
        ),
        onWindows: (_) async => true,
        onLinux: (linux) => linux.setAutoExposureLimits(
          minExposureTimeNs: minExposureTimeNs,
          maxExposureTimeNs: maxExposureTimeNs,
          minIso: minIso,
          maxIso: maxIso,
          slowestShutterSeconds: slowestShutterSeconds,
          fastestShutterSeconds: fastestShutterSeconds,
          enforceReciprocalShutter: enforceReciprocalShutter,
          reciprocalSafetyFactor: reciprocalSafetyFactor,
          effectiveFocalLengthMm: effectiveFocalLengthMm,
        ),
      );

  /// Half-presses the shutter (finger down / hardware key): triggers AF and locks focus (`S6`).
  Future<bool> prepareShutterHalfPress() async {
    final override = _driverOverride;
    if (override is ZslTextureCameraDriver) {
      return override.prepareShutterHalfPress();
    }
    if (override != null) return true;
    if (_usesNativeChannel) {
      return _invokeBool(
        HardwareCameraMethod.prepareShutterHalfPress,
        const <String, Object?>{},
      );
    }
    final winCamera = _windowsCamera;
    if (winCamera != null) {
      return winCamera.prepareShutterHalfPress();
    }
    final linuxCamera = _activeOrDiscoveredLinuxCamera;
    if (linuxCamera != null) {
      return linuxCamera.prepareShutterHalfPress();
    }
    return false;
  }

  /// Cancels an aborted shutter half-press AF/AE lock (`S6`, `AF-15`).
  Future<bool> cancelShutterHalfPress() async {
    if (_driverOverride != null) {
      return true;
    }
    final winCamera = _windowsCamera;
    if (winCamera != null) {
      winCamera.restorePostCaptureAeAfIfNeeded();
      return true;
    }
    final linuxCamera = _linuxCamera;
    if (linuxCamera != null) {
      await linuxCamera.restorePostCaptureAeAfIfNeeded();
      return true;
    }
    return invokeCancelShutterHalfPress();
  }

  /// Releases the shutter from the ZSL RAW ring buffer (`S6`), recording `exposureLatencyMs`.
  Future<CapturedPhotoBatch?> releaseShutterFromZslRing(
    HardwareCaptureRequest request,
  ) async {
    final override = _driverOverride;
    if (override is ZslTextureCameraDriver) {
      return override.releaseShutterFromZslRing(request);
    }
    return _capturePhotoViaMethod(
      request,
      HardwareCameraMethod.releaseShutterFromZslRing,
    );
  }

  /// Captures a full-resolution negative into the app capture cache.
  ///
  /// Returns `null` only when this platform has no camera stack at all.
  Future<HardwareCameraPhotoPayload?> captureStillPhoto(
    HardwareCaptureRequest request,
  ) =>
      _capturePhotoViaMethod(
        request,
        HardwareCameraMethod.captureStillPhoto,
      );

  Future<HardwareCameraPhotoPayload?> _capturePhotoViaMethod(
    HardwareCaptureRequest request,
    HardwareCameraMethod method,
  ) async {
    final override = _driverOverride;
    if (override != null) return override.captureStillPhoto(request);
    if (_usesNativeChannel) {
      final rawMap = await _invokeMap(
        method,
        encodeCaptureRequest(request),
      );
      return decodePhotoPayload(rawMap);
    }
    final winCamera = _windowsCamera;
    if (winCamera != null) return winCamera.captureJpeg();
    final linuxCamera = _activeOrDiscoveredLinuxCamera;
    if (linuxCamera != null) return linuxCamera.captureJpeg();
    return null;
  }

  /// Sets manual focus distance in meters and computes physical optical lens position.
  Future<bool> setFocusDistance(double distanceM) async {
    if (AppConstants.isInfinityFocus(distanceM)) {
      return setManualFocus(
        focusDioptersOrNorm: PlatformWebCameraController._normalizedMin,
      );
    }
    const diopterMin = 1.0 / AppConstants.maxFocusDistanceM;
    const diopterMax = 1.0 / AppConstants.minFocusDistanceM;
    final diopter = 1.0 /
        distanceM.clamp(
          AppConstants.minFocusDistanceM,
          AppConstants.maxFocusDistanceM,
        );
    final normalized = (diopter - diopterMin) / (diopterMax - diopterMin);
    return setManualFocus(
      focusDioptersOrNorm: normalized.clamp(
        PlatformWebCameraController._normalizedMin,
        PlatformWebCameraController._normalizedMax,
      ),
    );
  }

  /// Restores continuous autofocus tracking on hardware camera without resetting manual exposure (`AF-05`).
  Future<bool> setAutoFocus() => setManualFocus(focusDioptersOrNorm: -1.0);

  /// Sets point-of-interest focus and exposure coordinates from a viewfinder tap.
  Future<bool> setFocusPoint({required double x, required double y}) async {
    final w = _capabilities.sensorWidth > 0
        ? _capabilities.sensorWidth
        : PlatformWebCameraController.defaultSensorFallbackWidth;
    final h = _capabilities.sensorHeight > 0
        ? _capabilities.sensorHeight
        : PlatformWebCameraController.defaultSensorFallbackHeight;
    return setFocusMeteringPoint(
      normX: x.clamp(
        PlatformWebCameraController._normalizedMin,
        PlatformWebCameraController._normalizedMax,
      ),
      normY: y.clamp(
        PlatformWebCameraController._normalizedMin,
        PlatformWebCameraController._normalizedMax,
      ),
      sensorLeft: 0,
      sensorTop: 0,
      sensorRight: w,
      sensorBottom: h,
    );
  }

  /// Sets optical or digital zoom factor on hardware camera optics.
  Future<bool> setZoomFactor(double factor) async {
    if (_driverOverride != null || !_usesNativeChannel) return true;
    try {
      final res = await _activeChannel.invokeMethod<Object?>(
        HardwareCameraMethod.setZoomFactor.wire,
        encodeZoomFactor(factor),
      );
      final applied = res is! bool || res;
      if (applied) {
        EngineFrameStreamPump.wakeThrottledWait();
      }
      return applied;
    } on Object catch (e, st) {
      debugPrint('PlatformWebCameraController: setZoomFactor failed: $e\n$st');
      return false;
    }
  }

  /// Configures hardware flash / continuous LED torch and optional 20% AF-assist light.
  Future<bool> setFlashConfiguration({
    required FlashMode flashMode,
    required AfAssistLightMode afAssistLight,
  }) async {
    if (_driverOverride != null || !_usesNativeChannel) {
      return false;
    }
    try {
      return await _invokeBool(
        HardwareCameraMethod.setFlashConfiguration,
        encodeFlashConfiguration(
          flashMode: flashMode,
          afAssistLight: afAssistLight,
        ),
      );
    } on Object catch (e, st) {
      debugPrint(
        'PlatformWebCameraController: setFlashConfiguration failed: $e\n$st',
      );
      return false;
    }
  }
}
