import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import '../core/constants/app_constants.dart';
import '../core/constants/storage_constants.dart';
import '../core/constants/string_constants.dart';
import '../core/models/live_stream_size.dart';
import 'hardware_camera_adb_tether.dart';
import 'hardware_camera_channel.dart';
import 'hardware_camera_linux_v4l2.dart';
import 'hardware_camera_models.dart';
import 'hardware_camera_windows.dart';
import 'host_camera_platform.dart';
import 'io_camera/engine_frame_stream_pump.dart';
import 'io_camera/io_video_recorder_service.dart';
import 'native_rust_offload.dart';

export 'hardware_camera_channel.dart'
    show CameraThermalPressure, ThermalPressureFactor, ThermalPressureLevel;
export 'hardware_camera_models.dart';
export 'hardware_camera_windows.dart';
export 'host_camera_platform.dart';
export 'io_camera/mp4_box_container_builder.dart';
export 'video_recording_models.dart';
part 'camera_feed_io_video.dart';
part 'io_camera/camera_feed_io_switching.dart';
part 'io_camera/camera_feed_io_video_and_library.dart';

/// Native I/O hardware camera controller (`MethodChannel` for Android Camera2 /
/// iOS + macOS AVFoundation, V4L2 `/dev/video*` on Linux, DirectShow / Media Foundation on Windows).
///
/// Negatives are written by the native side into the app capture cache and
/// arrive here as [FileNegative] paths. Capture failures are thrown as
/// [HardwareCameraException]s; nothing is replaced by preview frames.
class PlatformWebCameraController {
  PlatformWebCameraController({
    HardwareCameraDriver? driverOverride,
    @visibleForTesting HostCameraPlatform? platformOverride,
    @visibleForTesting bool Function()? isIosOverride,
    @visibleForTesting Directory? captureCacheDirOverride,
    @visibleForTesting WindowsCameraDevice? windowsCameraOverride,
    @visibleForTesting WindowsProcessRunner? windowsProcessRunnerOverride,
  })  : _driverOverride = driverOverride,
        _hasPlatformOverride = platformOverride != null,
        _platform = platformOverride ?? HostCameraPlatform.current,
        _isIosOverride = isIosOverride,
        _captureCacheDirOverride = captureCacheDirOverride,
        _windowsCamera = windowsCameraOverride,
        _windowsProcessRunnerOverride = windowsProcessRunnerOverride {
    _ensureControlChannelHandler();
  }

  static const MethodChannel _channel =
      MethodChannel(HardwareCameraChannelName.methods);
  static const MethodChannel _controlChannel =
      MethodChannel(HardwareCameraChannelName.control);
  static const EventChannel _orientationChannel =
      EventChannel(HardwareCameraChannelName.orientation);
  static const String _noGpuViewfinderMessage =
      'The WebGPU canvas viewfinder only exists on web';
  static const String _appliedResultKey = 'applied';
  static const int _minCamerasToSwitch = 2;
  static const double _normalizedMin = 0.0;
  static const double _normalizedMax = 1.0;
  static const Duration _nativeChannelCallTimeout = Duration(seconds: 8);

  final HardwareCameraDriver? _driverOverride;
  final bool _hasPlatformOverride;
  final HostCameraPlatform _platform;
  final bool Function()? _isIosOverride;
  final Directory? _captureCacheDirOverride;
  final WindowsProcessRunner? _windowsProcessRunnerOverride;
  late final ThermalPressureChannelHub _thermalPressureHub =
      ThermalPressureChannelHub(
    listenEventChannel: _driverOverride == null && _isIosHost,
  );
  late final StreamController<CapturedRgbCameraFrame> _previewFrames =
      StreamController<CapturedRgbCameraFrame>.broadcast(
    onListen: _onPreviewFramesListened,
  );
  final StreamController<int?> _previewTextureIds =
      StreamController<int?>.broadcast(sync: true);
  final StreamController<HardwareShutterEvent> _hardwareShutterEvents =
      StreamController<HardwareShutterEvent>.broadcast(sync: true);
  bool _controlChannelHandlerAttached = false;
  HardwareCameraCapabilities _capabilities =
      const HardwareCameraCapabilities.noHardware();
  LiveStreamState _liveStreamState = LiveStreamState.stopped;
  CapturedRgbCameraFrame? _latestPolledFrame;
  int _width = 0;
  int _height = 0;
  bool _streaming = false;
  LinuxV4l2Camera? _linuxCamera;
  WindowsCameraDevice? _windowsCamera;
  AdbTetherCameraBridge? _adbTetherBridge;

  MethodChannel get _activeChannel =>
      _adbTetherBridge?.methodChannel ?? _channel;

  late final EngineFrameStreamPump _streamPump = EngineFrameStreamPump(
    channel: _channel,
    channelResolver: () => _activeChannel,
    previewFramesSink: _previewFrames,
    pollInterval: livePreviewPollInterval,
    pollIntervalResolver: resolveActivePollIntervalPlatform,
    decodeFrame: decodePreviewFrame,
    onRawFrameMapPolled: syncLiveStreamStateFromNativeMapPlatform,
    onFramePolled: (frame) {
      _latestPolledFrame = frame;
      if (!_usesNativeChannel && _videoRecorder.isRecordingVideo) {
        unawaited(_videoRecorder.ingestDesktopVideoFrame(frame));
      }
    },
    pollDesktopFrame: _pollDesktopPreviewFrame,
  );

  Future<CapturedRgbCameraFrame?> _pollDesktopPreviewFrame() async {
    if (_driverOverride != null || !_streaming || _usesNativeChannel) {
      return null;
    }
    final targetW = _effectiveStreamWidth;
    final targetH = _effectiveStreamHeight;
    if (_windowsCamera case final winCam?) {
      return winCam.capturePreviewRgbFrame(
        targetWidth: targetW,
        targetHeight: targetH,
      );
    }
    if (_linuxCamera case final linuxCam?) {
      return linuxCam.capturePreviewRgbFrame(
        targetWidth: targetW,
        targetHeight: targetH,
      );
    }
    return null;
  }

  late final IoVideoRecorderService _videoRecorder = IoVideoRecorderService(
    invokeRaw: _invokeRaw,
    invokeMap: _invokeMap,
    resolveCaptureCacheDir: _resolveCaptureCacheDir,
    grabCurrentRgbFrame: grabCurrentRgbFrame,
  );

  static const String _flutterTestEnvKey = 'FLUTTER_TEST';

  bool get _canPollDesktopFrames {
    if (_driverOverride != null || _usesNativeChannel) {
      return false;
    }
    final isFlutterTest = Platform.environment[_flutterTestEnvKey] == 'true';
    if (_windowsCamera != null) {
      return !isFlutterTest || _windowsProcessRunnerOverride != null;
    }
    return _linuxCamera != null && !isFlutterTest;
  }

  void _onPreviewFramesListened() {
    if (_streaming) {
      _scheduleEngineStreamPump();
    }
  }

  void _scheduleEngineStreamPump() {
    if (_driverOverride != null ||
        (!_usesNativeChannel && !_canPollDesktopFrames)) {
      return;
    }
    _streamPump.schedulePump(
      usesNativeChannel: _usesNativeChannel,
      isStreaming: () => _streaming,
    );
  }

  bool get _usesNativeChannel =>
      _platform.usesNativeChannel || _adbTetherBridge != null;

  /// Live viewfinder stream size for this host and display orientation (`S1`).
  LiveStreamSize liveStreamSize({required bool isLandscape}) =>
      _platform.liveStreamSize(
        isLandscape: isLandscape,
        hasDriverOverride: _driverOverride != null,
      );

  /// Whether the native session was last switched to Apple Log video.
  bool _videoModeIsLog = false;

  /// Whether the running recording locks the active physical camera (untouched
  /// iOS Apple Log or Android Camera2 HLG10 Surface capture).
  bool _recordingLockedCameraClip = false;

  LinuxV4l2Camera? get _activeOrDiscoveredLinuxCamera =>
      _linuxCamera ?? LinuxV4l2Camera.find();

  int get lastAppliedVideoExposureTimeNs =>
      _videoRecorder.lastAppliedVideoExposureTimeNs;

  bool get isSupported =>
      _driverOverride != null ||
      _usesNativeChannel ||
      _windowsCamera != null ||
      _platform == HostCameraPlatform.windows ||
      LinuxV4l2Camera.find() != null ||
      AdbTetherCameraBridge.isConfiguredInEnvironment;

  bool get isStreaming => _streaming;

  HardwareCameraCapabilities get capabilities => _capabilities;

  /// Latest polled sensor focus distance in diopters (`1 / meters`), when available.
  double? get latestSensorFocusDistanceDiopters => _driverOverride != null
      ? _driverOverride.grabCurrentRgbFrame()?.sensorFocusDistanceDiopters
      : _latestPolledFrame?.sensorFocusDistanceDiopters;

  /// Active viewfinder texture / render-mode registration (`S1`).
  LiveStreamState get liveStreamState {
    final override = _driverOverride;
    if (override is ZslTextureCameraDriver) {
      return LiveStreamState(
        started: _streaming,
        previewRenderMode: override.previewRenderMode,
        previewTextureId: override.previewTextureId,
      );
    }
    return _liveStreamState;
  }

  /// Registered Flutter texture ID (`SurfaceProducer` / `FlutterTexture`), if active (`S1`).
  int? get previewTextureId => liveStreamState.previewTextureId;

  /// Active viewfinder rendering mode (`S1`).
  PreviewRenderMode get previewRenderMode => liveStreamState.previewRenderMode;

  /// HTML element view ID (`null` on native I/O platforms).
  String? get htmlViewElementId => _liveStreamState.htmlViewElementId;

  /// Broadcast stream of active native preview texture IDs (`S1`).
  Stream<int?> get previewTextureIds => _previewTextureIds.stream;

  /// Hardware shutter button and Camera Control events from native Android/iOS plugins.
  Stream<HardwareShutterEvent> get hardwareShutterEvents {
    _ensureControlChannelHandler();
    return _hardwareShutterEvents.stream;
  }

  /// Injects a synthetic [HardwareShutterEvent] in widget/unit tests.
  void emitHardwareShutterEventForTesting(HardwareShutterEvent event) {
    if (!_hardwareShutterEvents.isClosed) {
      _hardwareShutterEvents.add(event);
    }
  }

  /// Enables or disables native hardware volume-key / Camera Control shutter interception.
  Future<bool> setHardwareShutterEnabled({required bool enabled}) async {
    if (_driverOverride != null || !_platform.usesNativeChannel) {
      return true;
    }
    _ensureControlChannelHandler();
    return _invokeControlBool(
      HardwareCameraMethod.setHardwareShutterEnabled,
      encodeHardwareShutterEnabled(enabled: enabled),
    );
  }

  /// Enables or disables Android's full-resolution off-thread Camera2 `Y`-plane QR scanner.
  Future<bool> setQrScannerEnabled({required bool enabled}) async {
    if (_driverOverride != null || _platform != HostCameraPlatform.android) {
      return true;
    }
    _ensureControlChannelHandler();
    return _invokeControlBool(
      HardwareCameraMethod.setQrScannerEnabled,
      encodeHardwareShutterEnabled(enabled: enabled),
    );
  }

  /// IO platforms scan QR codes directly from full-res Camera2 `Y`-plane (Android)
  /// or live preview RGB frames (iOS/macOS/desktop), so no extra snapshot is needed.
  QrScanRgbFrame? captureQrScanRgbFrame({int maxLongEdge = 640}) => null;

  bool get _isIosHost =>
      _isIosOverride?.call() ??
      (_hasPlatformOverride
          ? _platform == HostCameraPlatform.ios
          : Platform.isIOS);

  /// Broadcast stream of deduplicated iOS thermal & camera pressure snapshots.
  Stream<CameraThermalPressure> get thermalPressureStream {
    _ensureControlChannelHandler();
    return _thermalPressureHub.stream;
  }

  /// Most recent native thermal & camera system pressure snapshot.
  CameraThermalPressure get latestThermalPressure => _thermalPressureHub.latest;

  /// Injects a synthetic [CameraThermalPressure] event in widget/unit tests.
  void emitThermalPressureForTesting(CameraThermalPressure pressure) =>
      _thermalPressureHub.publish(pressure);

  /// Mirrors the Camera Control overlay layout and values to the iOS plugin
  /// (iOS 18+; non-iOS hosts skip the IPC round-trip completely).
  Future<bool> syncCameraControls(CameraControlsConfig config) async {
    if (_driverOverride != null || !_isIosHost) {
      return false;
    }
    return _invokeControlBool(
      HardwareCameraMethod.syncCameraControls,
      encodeCameraControls(config),
    );
  }

  Future<bool> _invokeControlBool(
    HardwareCameraMethod method,
    Map<String, Object?> arguments,
  ) async {
    try {
      final res = await _controlChannel.invokeMethod<Object?>(
        method.wire,
        arguments,
      );
      return res is! bool || res;
    } on MissingPluginException catch (err, st) {
      debugPrint(
        'PlatformWebCameraController: ${method.wire} missing plugin: $err\n$st',
      );
      return false;
    } on Object catch (err, st) {
      debugPrint(
        'PlatformWebCameraController: ${method.wire} error: $err\n$st',
      );
      return false;
    }
  }

  void _ensureControlChannelHandler() {
    if (_controlChannelHandlerAttached ||
        ServicesBinding.rootIsolateToken == null) {
      return;
    }
    _controlChannelHandlerAttached = true;
    _controlChannel.setMethodCallHandler(_handleControlMethodCall);
  }

  Future<Object?> _handleControlMethodCall(MethodCall call) async {
    if (call.method == HardwareCameraMethod.onHardwareShutterEvent.wire) {
      try {
        final event = decodeHardwareShutterEvent(call.arguments);
        if (event != null && !_hardwareShutterEvents.isClosed) {
          _hardwareShutterEvents.add(event);
          return true;
        }
        return false;
      } on Object catch (err, st) {
        debugPrint(
          'PlatformWebCameraController: invalid hardware shutter event: $err\n$st',
        );
        return false;
      }
    }
    if (call.method == HardwareCameraMethod.onThermalPressureChanged.wire) {
      return _thermalPressureHub.handleControlCallback(call.arguments);
    }
    if (call.method == HardwareCameraMethod.onPreviewTextureChanged.wire) {
      if (call.arguments case final Map<Object?, Object?> raw) {
        syncLiveStreamStateFromNativeMapPlatform(raw);
        return true;
      }
      return false;
    }
    return null;
  }

  /// Live preview frames from fallback frame streams or desktop V4L2 notifications.
  Stream<CapturedRgbCameraFrame> get previewFrames =>
      _driverOverride?.previewFrames() ?? _previewFrames.stream;

  /// Native platforms have no WebGPU canvas viewfinder; this stream never emits.
  Stream<GpuViewfinderReadback> get gpuViewfinderReadbacks =>
      const Stream<GpuViewfinderReadback>.empty();

  /// Only valid in [PreviewRenderMode.htmlElementCanvas], which native never uses.
  void applyGpuViewfinderRecipe(GpuViewfinderRecipe recipe) =>
      throw UnsupportedError(_noGpuViewfinderMessage);

  /// Only valid in [PreviewRenderMode.htmlElementCanvas], which native never uses.
  void applyGpuViewfinderView(GpuViewfinderView view) =>
      throw UnsupportedError(_noGpuViewfinderMessage);

  /// Device gravity (Android `TYPE_GRAVITY` / iOS CoreMotion); desktops report
  /// a single fixed upright vector.
  Stream<GravityVector> get gravityVectors {
    final override = _driverOverride;
    if (override != null) {
      return override.gravityVectors();
    }
    if (!_platform.hasGravitySensor) {
      return Stream<GravityVector>.value(GravityVector.fixedUpright);
    }
    return transformNativeGravityStream(
      _orientationChannel.receiveBroadcastStream(),
    );
  }

  /// Capabilities after a native camera call failed: a denied permission gets a
  /// dedicated, actionable state instead of the raw `PlatformException` text.
  static HardwareCameraCapabilities _capabilitiesAfterNativeFailure(
    Object err, {
    required String reason,
  }) {
    if (err is PlatformException &&
        err.code == HardwareCameraErrorCode.permissionRequired) {
      return const HardwareCameraCapabilities.noHardware(
        reason: StringConstants.cameraPermissionDeniedDetail,
        permissionDenied: true,
      );
    }
    return HardwareCameraCapabilities.noHardware(reason: reason);
  }

  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async {
    final override = _driverOverride;
    if (override != null) {
      _capabilities = await override.probeCapabilities(lensFacing: lensFacing);
      return _capabilities;
    }

    if (_usesNativeChannel) {
      try {
        final rawMap = await _invokeMap(
          HardwareCameraMethod.probeCapabilities,
          <String, Object?>{HardwareCameraArg.lensFacing: lensFacing.wire},
        );
        _capabilities = decodeCapabilities(rawMap);
        return _capabilities;
      } on MissingPluginException catch (err, st) {
        debugPrint(
          'PlatformWebCameraController: probeCapabilities missing plugin: $err\n$st',
        );
        _capabilities = HardwareCameraCapabilities.noHardware(
          reason: err.message ?? 'Native camera plugin not found',
        );
        return _capabilities;
      } on Object catch (err, st) {
        debugPrint(
          'PlatformWebCameraController: probeCapabilities error: $err\n$st',
        );
        _capabilities = _capabilitiesAfterNativeFailure(
          err,
          reason: 'Camera probe failed: $err',
        );
        return _capabilities;
      }
    }

    if (_platform == HostCameraPlatform.windows || _windowsCamera != null) {
      return probeWindowsCapabilitiesPlatform();
    }

    final existingCamera = _linuxCamera;
    if (existingCamera != null) {
      final allCameras = await LinuxV4l2Camera.findAll();
      try {
        _capabilities = await existingCamera.probe(allCameras: allCameras);
        return _capabilities;
      } on Object catch (err, st) {
        debugPrint(
          'PlatformWebCameraController: existingCamera probe failed: $err\n$st',
        );
        _linuxCamera = null;
      }
    }

    final allCameras = await LinuxV4l2Camera.findAll();
    final primaryCamera = allCameras.firstOrNull;
    if (primaryCamera != null) {
      _linuxCamera = primaryCamera;
      try {
        _capabilities = await primaryCamera.probe(allCameras: allCameras);
      } on Object catch (err, st) {
        debugPrint(
          'PlatformWebCameraController: primaryCamera probe failed: $err\n$st',
        );
        _capabilities = HardwareCameraCapabilities.noHardware(reason: '$err');
      }
      return _capabilities;
    }

    final tether = await AdbTetherCameraBridge.connectFromEnvironment(
      cacheDirOverride: _captureCacheDirOverride,
    );
    if (tether != null) {
      _adbTetherBridge = tether;
      try {
        final rawMap = await _invokeMap(
          HardwareCameraMethod.probeCapabilities,
          <String, Object?>{HardwareCameraArg.lensFacing: lensFacing.wire},
        );
        _capabilities = decodeCapabilities(rawMap);
        return _capabilities;
      } on Object catch (err, st) {
        debugPrint(
          'PlatformWebCameraController: ADB tether probe failed: $err\n$st',
        );
        _adbTetherBridge = null;
        await tether.close();
      }
    }

    _capabilities = const HardwareCameraCapabilities.noHardware(
      reason: 'No physical camera hardware connected to device',
    );
    return _capabilities;
  }

  /// Starts the live viewfinder stream and returns its [LiveStreamState] (`S1`).
  Future<LiveStreamState> startLiveStream({
    required int targetWidth,
    required int targetHeight,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async {
    await startVideoStream(
      targetWidth: targetWidth,
      targetHeight: targetHeight,
      lensFacing: lensFacing,
    );
    return _liveStreamState;
  }

  Future<bool> startVideoStream({
    required int targetWidth,
    required int targetHeight,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async {
    if (targetWidth <= 0 || targetHeight <= 0) {
      return false;
    }
    _width = targetWidth;
    _height = targetHeight;

    final override = _driverOverride;
    if (override != null) {
      return _startOverrideVideoStream(
        override: override,
        targetWidth: targetWidth,
        targetHeight: targetHeight,
        lensFacing: lensFacing,
      );
    }

    if (_usesNativeChannel ||
        (_linuxCamera == null &&
            _platform != HostCameraPlatform.windows &&
            AdbTetherCameraBridge.isConfiguredInEnvironment &&
            LinuxV4l2Camera.find() == null)) {
      return _startNativeChannelVideoStream(
        targetWidth: targetWidth,
        targetHeight: targetHeight,
        lensFacing: lensFacing,
      );
    }

    return _startLinuxVideoStream(lensFacing: lensFacing);
  }

  Future<bool> _startOverrideVideoStream({
    required HardwareCameraDriver override,
    required int targetWidth,
    required int targetHeight,
    required CameraLensFacing lensFacing,
  }) async {
    _capabilities = await override.probeCapabilities(lensFacing: lensFacing);
    _streaming = await override.startLiveStream(
      targetWidth: targetWidth,
      targetHeight: targetHeight,
      lensFacing: lensFacing,
    );
    if (override is ZslTextureCameraDriver) {
      _liveStreamState = LiveStreamState(
        started: _streaming,
        previewRenderMode: override.previewRenderMode,
        previewTextureId: override.previewTextureId,
      );
    } else {
      _liveStreamState = LiveStreamState(
        started: _streaming,
        previewRenderMode: PreviewRenderMode.engineFrameStream,
      );
    }
    _emitPreviewTextureId(_liveStreamState.previewTextureId);
    return _streaming;
  }

  Future<bool> _startNativeChannelVideoStream({
    required int targetWidth,
    required int targetHeight,
    required CameraLensFacing lensFacing,
  }) async {
    var invokedStartLiveStream = false;
    try {
      await probeCapabilities(lensFacing: lensFacing)
          .timeout(_nativeChannelCallTimeout);
      invokedStartLiveStream = true;
      final rawResult = await _activeChannel.invokeMethod<Object?>(
        HardwareCameraMethod.startLiveStream.wire,
        <String, Object?>{
          HardwareCameraArg.width: targetWidth,
          HardwareCameraArg.height: targetHeight,
          HardwareCameraArg.lensFacing: lensFacing.wire,
          HardwareCameraKey.previewRenderMode:
              requestedNativePreviewRenderModePlatform.wire,
        },
      ).timeout(_nativeChannelCallTimeout);
      final state = decodeLiveStreamResult(rawResult);
      _liveStreamState = state;
      _streaming = state.started;
      if (state.started && _capabilities.physicalCameras.length <= 1) {
        await probeCapabilities(lensFacing: lensFacing)
            .timeout(_nativeChannelCallTimeout);
      }
      _emitPreviewTextureId(state.previewTextureId);
      if (_streaming && _previewFrames.hasListener) {
        _scheduleEngineStreamPump();
      }
      return _streaming;
    } on TimeoutException catch (err, st) {
      debugPrint(
        'PlatformWebCameraController: startLiveStream timed out: $err\n$st',
      );
      if (invokedStartLiveStream) {
        unawaited(
          _activeChannel
              .invokeMethod<Object?>(HardwareCameraMethod.stopLiveStream.wire)
              .catchError((Object stopErr, StackTrace stopSt) {
            debugPrint(
              'PlatformWebCameraController: stopLiveStream after timeout failed: $stopErr\n$stopSt',
            );
            return null;
          }),
        );
      }
      _capabilities = _capabilitiesAfterNativeFailure(
        err,
        reason: 'Camera start failed: $err',
      );
      _liveStreamState = LiveStreamState.stopped;
      _streaming = false;
      _emitPreviewTextureId(null);
      return false;
    } on Object catch (err, st) {
      debugPrint(
          'PlatformWebCameraController: startLiveStream failed: $err\n$st');
      _capabilities = _capabilitiesAfterNativeFailure(
        err,
        reason: 'Camera start failed: $err',
      );
      _liveStreamState = LiveStreamState.stopped;
      _streaming = false;
      _emitPreviewTextureId(null);
      return false;
    }
  }

  Future<bool> _activateDesktopEngineFrameStream(
    CameraLensFacing lensFacing,
  ) async {
    await probeCapabilities(lensFacing: lensFacing);
    _streaming = _capabilities.hasCameraHardware;
    _liveStreamState = LiveStreamState(
      started: _streaming,
      previewRenderMode: PreviewRenderMode.engineFrameStream,
    );
    _emitPreviewTextureId(null);
    if (_streaming && _previewFrames.hasListener) {
      _scheduleEngineStreamPump();
    }
    return _streaming;
  }

  Future<bool> _startLinuxVideoStream({
    required CameraLensFacing lensFacing,
  }) async {
    try {
      if (_platform == HostCameraPlatform.windows || _windowsCamera != null) {
        await _activateDesktopEngineFrameStream(lensFacing);
        final winCam = _windowsCamera;
        if (_streaming && winCam != null && _width > 0 && _height > 0) {
          final initialFrame = await winCam.capturePreviewRgbFrame(
            targetWidth: _width,
            targetHeight: _height,
          );
          if (initialFrame != null) {
            notifyDesktopFrameAvailable(initialFrame);
          }
        }
        return _streaming;
      }

      var camera = _linuxCamera;
      if (camera == null) {
        final allCameras = await LinuxV4l2Camera.findAll();
        camera = allCameras.firstOrNull;
        if (camera != null) {
          _linuxCamera = camera;
        }
      }
      if (camera != null) {
        final started = await _activateDesktopEngineFrameStream(lensFacing);
        if (started && _width > 0 && _height > 0) {
          final initialFrame = await camera.capturePreviewRgbFrame(
            targetWidth: _width,
            targetHeight: _height,
          );
          if (initialFrame != null) {
            notifyDesktopFrameAvailable(initialFrame);
          }
        }
        return started;
      }
      _liveStreamState = LiveStreamState.stopped;
      _streaming = false;
      return false;
    } on Object catch (err, st) {
      debugPrint(
        'PlatformWebCameraController: _startLinuxVideoStream error: $err\n$st',
      );
      _liveStreamState = LiveStreamState.stopped;
      _streaming = false;
      return false;
    }
  }

  /// Event-driven frame notification for desktop V4L2 / engine-graded streams (`S1`).
  void notifyDesktopFrameAvailable(CapturedRgbCameraFrame frame) {
    if (!_streaming || _previewFrames.isClosed) {
      return;
    }
    _latestPolledFrame = frame;
    if (!_usesNativeChannel && _videoRecorder.isRecordingVideo) {
      unawaited(_videoRecorder.ingestDesktopVideoFrame(frame));
    }
    _previewFrames.add(frame);
  }

  /// Whether a camera switch may run now: always when idle; while recording
  /// only when the native plugin keeps the recording running across the switch.
  bool get _canSwitchCameraNow =>
      !_videoRecorder.isRecordingVideo ||
      (_usesNativeChannel && _capabilities.supportsCameraSwitchWhileRecording);

  /// Whether the active camera can switch lenses/facing mid-recording.
  bool get supportsCameraSwitchWhileRecording =>
      _usesNativeChannel && _capabilities.supportsCameraSwitchWhileRecording;

  /// Whether the active camera can take a still while a recording runs.
  bool get supportsStillCaptureWhileRecording =>
      _usesNativeChannel && _capabilities.supportsStillCaptureWhileRecording;

  /// Whether the active/most recent recording started without microphone audio
  /// because OS microphone permission was denied.
  bool get lastRecordingAudioPermissionDenied =>
      _videoRecorder.lastRecordingAudioPermissionDenied;

  /// Selects a specific physical camera lens by `cameraId` (`S3`).
  Future<bool> selectPhysicalCamera(String cameraId) async {
    if (_driverOverride != null) {
      return true;
    }
    if (!_canSwitchCameraNow) {
      debugPrint(
        'PlatformWebCameraController: cannot switch camera while recording video',
      );
      return false;
    }
    if (_usesNativeChannel) {
      return selectNativePhysicalCameraPlatform(cameraId);
    }
    if (_platform == HostCameraPlatform.windows || _windowsCamera != null) {
      return selectWindowsPhysicalCameraPlatform(cameraId);
    }
    if (Platform.isLinux) {
      final devFile = File(cameraId);
      final exists = isNativeRustOffloadSynchronous
          ? devFile.existsSync()
          : await devFile.exists();
      if (exists) {
        return selectLinuxPhysicalCameraPlatform(cameraId);
      }
    }
    return false;
  }

  CapturedRgbCameraFrame? grabCurrentRgbFrame() {
    if (!_streaming || _width <= 0 || _height <= 0) {
      return null;
    }
    final override = _driverOverride;
    if (override != null) {
      return override.grabCurrentRgbFrame();
    }
    return _latestPolledFrame;
  }

  Future<Directory> _resolveCaptureCacheDir() async {
    final dir = _captureCacheDirOverride ??
        Directory(
          '${Directory.systemTemp.path}/${StorageConstants.videoCapturesTempSubdir}',
        );
    if (isNativeRustOffloadSynchronous) {
      if (!dir.existsSync()) {
        dir.createSync(recursive: true);
      }
    } else {
      await dir.create(recursive: true);
    }
    return dir;
  }

  void _emitPreviewTextureId(int? textureId) {
    if (!_previewTextureIds.isClosed) {
      _previewTextureIds.add(textureId);
    }
  }

  void stopVideoStream() {
    _streaming = false;
    _streamPump.stop();
    _latestPolledFrame = null;
    _liveStreamState = LiveStreamState.stopped;
    _emitPreviewTextureId(null);
    final override = _driverOverride;
    if (override != null) {
      override.stopLiveStream();
      return;
    }
    if (_usesNativeChannel) {
      unawaited(
        _activeChannel
            .invokeMethod<Object?>(HardwareCameraMethod.stopLiveStream.wire)
            .catchError((Object e, StackTrace st) {
          debugPrint(
              'PlatformWebCameraController: stopLiveStream failed: $e\n$st');
          return null;
        }),
      );
      return;
    }
    final winCam = _windowsCamera;
    if (winCam != null) {
      unawaited(winCam.stopPreviewStream());
    }
    final linuxCam = _linuxCamera;
    if (linuxCam != null) {
      unawaited(linuxCam.stopPreviewStream());
    }
  }

  static const int defaultSensorFallbackWidth = 4032;
  static const int defaultSensorFallbackHeight = 3024;

  /// Switches camera lens facing when a secondary camera is available, or toggles
  /// Selfie facing (`front` <-> `back`) when a single desktop webcam is attached.
  Future<bool> switchCamera() async {
    if (!_canSwitchCameraNow) {
      return false;
    }
    final previousCaps = _capabilities;
    final targetFacing = previousCaps.lensFacing == CameraLensFacing.front
        ? CameraLensFacing.back
        : CameraLensFacing.front;

    final override = _driverOverride;
    if (override != null) {
      return switchOverrideCameraPlatform(
        override: override,
        previousCaps: previousCaps,
        targetFacing: targetFacing,
      );
    }

    if (!_usesNativeChannel) {
      if (_platform == HostCameraPlatform.windows || _windowsCamera != null) {
        return switchWindowsCameraPlatform(
          previousCaps: previousCaps,
          targetFacing: targetFacing,
        );
      }
      return switchLinuxCameraPlatform(
        previousCaps: previousCaps,
        targetFacing: targetFacing,
      );
    }

    return switchNativeChannelCameraPlatform(
      previousCaps: previousCaps,
      targetFacing: targetFacing,
    );
  }

  Future<Object?> _invokeRaw(
    HardwareCameraMethod method,
    Map<String, Object?> arguments,
  ) async {
    try {
      return await _activeChannel.invokeMethod<Object?>(method.wire, arguments);
    } on PlatformException catch (err, st) {
      debugPrint(
        'PlatformWebCameraController: _invokeRaw ${method.wire} error: $err\n$st',
      );
      throw HardwareCaptureFailedException(
        code: err.code,
        message: err.message ?? method.wire,
      );
    }
  }

  Future<bool> _invokeBool(
    HardwareCameraMethod method,
    Map<String, Object?> arguments,
  ) async {
    try {
      final result = await _invokeRaw(method, arguments);
      if (result is bool) {
        return result;
      }
      if (result is Map<Object?, Object?>) {
        final applied = result[_appliedResultKey];
        if (applied is bool) {
          return applied;
        }
        final started = result[HardwareCameraKey.started];
        if (started is bool) {
          return started;
        }
        return result.isNotEmpty;
      }
      throw HardwareCameraProtocolException(
        '${method.wire}: expected a bool result, got ${result.runtimeType}',
      );
    } on HardwareCaptureFailedException catch (err) {
      if (err.code == HardwareCameraErrorCode.notActive) {
        return false;
      }
      rethrow;
    } on MissingPluginException catch (err, st) {
      debugPrint(
        'PlatformWebCameraController: ${method.wire} missing plugin: $err\n$st',
      );
      return false;
    }
  }

  /// Invokes [method] and requires a map result; native errors become
  /// [HardwareCaptureFailedException], a `null` result a protocol error.
  Future<Map<Object?, Object?>> _invokeMap(
    HardwareCameraMethod method,
    Map<String, Object?> arguments,
  ) async {
    final result = await _invokeRaw(method, arguments);
    if (result is Map<Object?, Object?>) {
      return result;
    }
    throw HardwareCameraProtocolException(
      '${method.wire}: expected a map result, got ${result.runtimeType}',
    );
  }

  void dispose() {
    if (_videoRecorder.isRecordingVideo) {
      _videoRecorder.cancelActiveRecording();
    }
    stopVideoStream();
    final tether = _adbTetherBridge;
    _adbTetherBridge = null;
    if (tether != null) {
      unawaited(tether.close());
    }
    if (_controlChannelHandlerAttached &&
        ServicesBinding.rootIsolateToken != null) {
      _controlChannel.setMethodCallHandler(null);
      _controlChannelHandlerAttached = false;
    }
    unawaited(_previewFrames.close());
    unawaited(_previewTextureIds.close());
    unawaited(_hardwareShutterEvents.close());
    _thermalPressureHub.dispose();
  }
}
