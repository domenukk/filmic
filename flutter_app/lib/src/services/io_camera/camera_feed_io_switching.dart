part of '../camera_feed_io.dart';

extension PlatformWebCameraSwitching on PlatformWebCameraController {
  /// Combined gravity + OS display rotation stream (`0`/`90`/`180`/`270` CCW).
  Stream<GravityOrientationSample> get orientationSamples {
    final override = _driverOverride;
    if (override != null) {
      return override.gravityVectors().map(
        (gravity) => GravityOrientationSample(gravity: gravity),
      );
    }
    if (!_platform.hasGravitySensor) {
      return Stream<GravityOrientationSample>.value(
        const GravityOrientationSample(
          gravity: GravityVector.fixedUpright,
          displayRotationDegrees: 0,
        ),
      );
    }
    return transformNativeOrientationStream(
      PlatformWebCameraController._orientationChannel.receiveBroadcastStream(),
    );
  }

  PreviewRenderMode get requestedNativePreviewRenderModePlatform =>
      _platform == HostCameraPlatform.android && _adbTetherBridge == null
      ? PreviewRenderMode.flutterTexture
      : PreviewRenderMode.engineFrameStream;

  Duration resolveActivePollIntervalPlatform() {
    if (_liveStreamState.usesFlutterTexture &&
        !EngineFrameStreamPump.preferFullRatePolling) {
      return EngineFrameStreamPump.preferScopeRatePolling
          ? EngineFrameStreamPump.textureScopePollInterval
          : EngineFrameStreamPump.textureIdlePollInterval;
    }
    return livePreviewPollInterval;
  }

  void syncLiveStreamStateFromNativeMapPlatform(Map<Object?, Object?> map) {
    final rawMode = map[HardwareCameraKey.previewRenderMode];
    if (rawMode is! String) {
      return;
    }
    final PreviewRenderMode nextMode;
    try {
      nextMode = PreviewRenderMode.fromWire(rawMode);
    } on HardwareCameraProtocolException catch (err) {
      debugPrint(
        'PlatformWebCameraController: ignoring unknown native render mode: $err',
      );
      return;
    }
    final rawTextureId = map[HardwareCameraKey.previewTextureId];
    final nextTextureId =
        nextMode == PreviewRenderMode.flutterTexture && rawTextureId is int
        ? rawTextureId
        : null;
    final rawTexW = map[HardwareCameraKey.previewTextureWidth];
    final rawTexH = map[HardwareCameraKey.previewTextureHeight];
    final hasExplicitDims =
        rawTexW is int && rawTexW > 0 && rawTexH is int && rawTexH > 0;
    final int? nextTexW = nextTextureId == null
        ? null
        : (hasExplicitDims
              ? rawTexW
              : (nextTextureId == _liveStreamState.previewTextureId
                    ? _liveStreamState.previewTextureWidth
                    : null));
    final int? nextTexH = nextTextureId == null
        ? null
        : (hasExplicitDims
              ? rawTexH
              : (nextTextureId == _liveStreamState.previewTextureId
                    ? _liveStreamState.previewTextureHeight
                    : null));
    if (_liveStreamState.previewRenderMode == nextMode &&
        _liveStreamState.previewTextureId == nextTextureId &&
        _liveStreamState.previewTextureWidth == nextTexW &&
        _liveStreamState.previewTextureHeight == nextTexH) {
      return;
    }
    _liveStreamState = LiveStreamState(
      started: _streaming,
      previewRenderMode: nextMode,
      previewTextureId: nextTextureId,
      previewTextureWidth: nextTexW,
      previewTextureHeight: nextTexH,
      htmlViewElementId: _liveStreamState.htmlViewElementId,
    );
    _emitPreviewTextureId(nextTextureId);
  }

  int get _effectiveStreamWidth =>
      _width > 0 ? _width : AppConstants.viewfinderDefaultWidth;

  int get _effectiveStreamHeight =>
      _height > 0 ? _height : AppConstants.viewfinderDefaultHeight;

  Future<List<WindowsCameraDevice>> _findWindowsCameras() =>
      WindowsCameraDevice.findAll(
        processRunner: _windowsProcessRunnerOverride,
        forcePlatformCheck:
            _windowsProcessRunnerOverride == null &&
            _platform != HostCameraPlatform.windows,
      );

  Future<HardwareCameraCapabilities> probeWindowsCapabilitiesPlatform() async {
    final allWinCameras = await _findWindowsCameras();
    final activeWin = _windowsCamera ?? allWinCameras.firstOrNull;
    if (activeWin != null) {
      _windowsCamera = activeWin;
      try {
        _capabilities = await activeWin.probe(
          allCameras: allWinCameras.isNotEmpty ? allWinCameras : null,
        );
        return _capabilities;
      } on Object catch (err, st) {
        debugPrint(
          'PlatformWebCameraController: Windows camera probe failed: $err\n$st',
        );
        _capabilities = HardwareCameraCapabilities.noHardware(reason: '$err');
        return _capabilities;
      }
    }
    _capabilities = const HardwareCameraCapabilities.noHardware(
      reason: 'No physical camera hardware connected to device',
    );
    return _capabilities;
  }

  Future<bool> selectNativePhysicalCameraPlatform(String cameraId) async {
    try {
      _latestPolledFrame = null;
      final result = await _invokeRaw(
        HardwareCameraMethod.selectPhysicalCamera,
        encodeSelectPhysicalCamera(cameraId),
      );
      if (result is Map<Object?, Object?>) {
        _capabilities = decodeCapabilities(result);
        syncLiveStreamStateFromNativeMapPlatform(result);
        if (_streaming && _previewFrames.hasListener) {
          EngineFrameStreamPump.requestImmediateFirstFrame();
          _scheduleEngineStreamPump();
        }
        return true;
      }
      if (result is bool) {
        if (result) {
          _capabilities = await probeCapabilities();
          if (_streaming && _previewFrames.hasListener) {
            EngineFrameStreamPump.requestImmediateFirstFrame();
            _scheduleEngineStreamPump();
          }
        }
        return result;
      }
      throw HardwareCameraProtocolException(
        '${HardwareCameraMethod.selectPhysicalCamera.wire}: expected bool or map, got ${result.runtimeType}',
      );
    } on MissingPluginException catch (err, st) {
      debugPrint(
        'PlatformWebCameraController: selectPhysicalCamera missing plugin: $err\n$st',
      );
      return false;
    } on Object catch (err, st) {
      debugPrint(
        'PlatformWebCameraController: selectPhysicalCamera failed: $err\n$st',
      );
      return false;
    }
  }

  Future<bool> selectWindowsPhysicalCameraPlatform(String cameraId) async {
    final previousCamera = _windowsCamera;
    final winCameras = await _findWindowsCameras();
    final matchesDiscovered = winCameras.any(
      (cam) => cam.deviceName == cameraId,
    );
    if (!matchesDiscovered && previousCamera?.deviceName != cameraId) {
      return false;
    }
    final wasStreaming = _streaming;
    if (wasStreaming) {
      stopVideoStream();
    }
    _latestPolledFrame = null;
    final previousCapabilities = _capabilities;
    final nextWin = WindowsCameraDevice(
      cameraId,
      processRunner: _windowsProcessRunnerOverride,
      captureCacheDirOverride: _captureCacheDirOverride,
    );
    _windowsCamera = nextWin;
    try {
      _capabilities = await nextWin.probe(
        allCameras: winCameras.isNotEmpty ? winCameras : null,
      );
    } on Object catch (err, st) {
      debugPrint(
        'PlatformWebCameraController: selectWindowsPhysicalCamera failed for $cameraId: $err\n$st',
      );
      _capabilities = HardwareCameraCapabilities.noHardware(reason: '$err');
    }
    final succeeded = _capabilities.hasCameraHardware;
    if (!succeeded) {
      _windowsCamera = previousCamera;
      _capabilities = previousCapabilities;
    }
    if (wasStreaming && _capabilities.hasCameraHardware) {
      await startVideoStream(
        targetWidth: _effectiveStreamWidth,
        targetHeight: _effectiveStreamHeight,
      );
    }
    return succeeded;
  }

  Future<bool> selectLinuxPhysicalCameraPlatform(String cameraId) async {
    final linuxCamera = LinuxV4l2Camera(cameraId);
    final wasStreaming = _streaming;
    if (wasStreaming) {
      stopVideoStream();
    }
    _latestPolledFrame = null;
    final previousCamera = _linuxCamera;
    final previousCapabilities = _capabilities;
    _linuxCamera = linuxCamera;
    try {
      final allCameras = await LinuxV4l2Camera.findAll();
      _capabilities = await linuxCamera.probe(
        allCameras: allCameras.isNotEmpty ? allCameras : null,
      );
    } on Object catch (err, st) {
      debugPrint(
        'PlatformWebCameraController: selectPhysicalCamera failed for $cameraId: $err\n$st',
      );
      _capabilities = HardwareCameraCapabilities.noHardware(reason: '$err');
    }
    final succeeded = _capabilities.hasCameraHardware;
    if (!succeeded) {
      _linuxCamera = previousCamera;
      _capabilities = previousCapabilities;
    }
    if (wasStreaming && _capabilities.hasCameraHardware) {
      await startVideoStream(
        targetWidth: _effectiveStreamWidth,
        targetHeight: _effectiveStreamHeight,
      );
    }
    return succeeded;
  }

  Future<bool> switchOverrideCameraPlatform({
    required HardwareCameraDriver override,
    required HardwareCameraCapabilities previousCaps,
    required CameraLensFacing targetFacing,
  }) async {
    final nextCaps = await override.probeCapabilities(lensFacing: targetFacing);
    if (!nextCaps.hasCameraHardware ||
        (nextCaps.lensFacing != targetFacing &&
            nextCaps.cameraId == previousCaps.cameraId)) {
      return false;
    }
    if (_streaming) {
      final started = await override.startLiveStream(
        targetWidth: _effectiveStreamWidth,
        targetHeight: _effectiveStreamHeight,
        lensFacing: targetFacing,
      );
      if (!started) {
        _capabilities = previousCaps;
        return false;
      }
    }
    _capabilities = nextCaps;
    return true;
  }

  Future<bool> switchWindowsCameraPlatform({
    required HardwareCameraCapabilities previousCaps,
    required CameraLensFacing targetFacing,
  }) async {
    final winCameras = await _findWindowsCameras();
    if (winCameras.isEmpty) {
      return false;
    }
    if (winCameras.length < PlatformWebCameraController._minCamerasToSwitch) {
      _capabilities = await winCameras.first.probe(
        allCameras: winCameras,
        lensFacing: targetFacing,
      );
      return _capabilities.hasCameraHardware;
    }
    final currentIdx = winCameras.indexWhere(
      (c) => c.deviceName == previousCaps.cameraId,
    );
    final nextIdx = currentIdx >= 0 ? (currentIdx + 1) % winCameras.length : 0;
    final nextWin = winCameras[nextIdx];
    if (nextWin.deviceName == previousCaps.cameraId) {
      return false;
    }
    return selectPhysicalCamera(nextWin.deviceName);
  }

  Future<bool> switchLinuxCameraPlatform({
    required HardwareCameraCapabilities previousCaps,
    required CameraLensFacing targetFacing,
  }) async {
    final allCameras = await LinuxV4l2Camera.findAll();
    if (allCameras.isEmpty) {
      return false;
    }
    if (allCameras.length < PlatformWebCameraController._minCamerasToSwitch) {
      _capabilities = await allCameras.first.probe(
        allCameras: allCameras,
        lensFacing: targetFacing,
      );
      return _capabilities.hasCameraHardware;
    }
    final currentIndex = allCameras.indexWhere(
      (c) => c.devicePath == previousCaps.cameraId,
    );
    final nextIndex = currentIndex >= 0
        ? (currentIndex + 1) % allCameras.length
        : 0;
    final nextCamera = allCameras[nextIndex];
    if (nextCamera.devicePath == previousCaps.cameraId) {
      return false;
    }
    final switched = await selectPhysicalCamera(nextCamera.devicePath);
    if (!switched) {
      _capabilities = previousCaps;
      return false;
    }
    return true;
  }

  Future<bool> switchNativeChannelCameraPlatform({
    required HardwareCameraCapabilities previousCaps,
    required CameraLensFacing targetFacing,
  }) async {
    final nextCaps = await probeCapabilities(lensFacing: targetFacing);
    if (!nextCaps.hasCameraHardware ||
        (nextCaps.lensFacing != targetFacing &&
            nextCaps.cameraId == previousCaps.cameraId)) {
      _capabilities = previousCaps;
      return false;
    }

    var switched = false;
    final targetCameraId = nextCaps.cameraId;
    if (targetCameraId != null && targetCameraId != previousCaps.cameraId) {
      switched = await selectPhysicalCamera(targetCameraId);
    }
    if (!switched && _streaming) {
      switched = await startVideoStream(
        targetWidth: _effectiveStreamWidth,
        targetHeight: _effectiveStreamHeight,
        lensFacing: targetFacing,
      );
    }
    if (!switched &&
        (targetCameraId == null || nextCaps.lensFacing == targetFacing) &&
        !_streaming) {
      switched = true;
    }
    if (!switched) {
      _capabilities = previousCaps;
      return false;
    }
    if (!_capabilities.hasCameraHardware ||
        (targetCameraId != null && _capabilities.cameraId != targetCameraId)) {
      _capabilities = nextCaps;
    }
    EngineFrameStreamPump.requestImmediateFirstFrame();
    return true;
  }
}
