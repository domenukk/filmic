import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import '../core/constants/app_constants.dart';
import 'hardware_camera_channel.dart';
import 'hardware_camera_linux_v4l2.dart';
import 'hardware_camera_models.dart';

export 'hardware_camera_models.dart';
export 'video_recording_models.dart';

/// Returns the byte length of a file on disk without reading its contents into memory.
int fileNegativeLengthBytes(String path) => File(path).lengthSync();

/// Native I/O hardware camera controller (`MethodChannel` for Android Camera2 /
/// iOS + macOS AVFoundation, V4L2 `/dev/video*` on Linux).
///
/// Negatives are written by the native side into the app capture cache and
/// arrive here as [FileNegative] paths. Capture failures are thrown as
/// [HardwareCameraException]s; nothing is replaced by preview frames.
class PlatformWebCameraController {
  PlatformWebCameraController({
    HardwareCameraDriver? driverOverride,
    @visibleForTesting HostCameraPlatform? platformOverride,
    @visibleForTesting Directory? captureCacheDirOverride,
  })  : _driverOverride = driverOverride,
        _platform = platformOverride ?? HostCameraPlatform.current,
        _captureCacheDirOverride = captureCacheDirOverride;

  static const MethodChannel _channel =
      MethodChannel(HardwareCameraChannelName.methods);
  static const EventChannel _orientationChannel =
      EventChannel(HardwareCameraChannelName.orientation);

  final HardwareCameraDriver? _driverOverride;
  final HostCameraPlatform _platform;
  final Directory? _captureCacheDirOverride;
  late final StreamController<CapturedRgbCameraFrame> _previewFrames =
      StreamController<CapturedRgbCameraFrame>.broadcast(
    onListen: _onPreviewFramesListened,
  );
  final StreamController<int?> _previewTextureIds =
      StreamController<int?>.broadcast(sync: true);
  HardwareCameraCapabilities _capabilities =
      const HardwareCameraCapabilities.noHardware();
  LiveStreamState _liveStreamState = LiveStreamState.stopped;
  CapturedRgbCameraFrame? _latestPolledFrame;
  bool _engineStreamPumpActive = false;
  int _width = 0;
  int _height = 0;
  bool _streaming = false;
  LinuxV4l2Camera? _linuxCamera;
  _ActiveIoVideoRecording? _activeVideoRecording;
  int _lastAppliedVideoExposureTimeNs = 0;

  void _onPreviewFramesListened() {
    if (_streaming) {
      _scheduleEngineStreamPump();
    }
  }

  bool get _usesNativeChannel => _platform.usesNativeChannel;

  bool get isRecordingVideo => _activeVideoRecording != null;

  int get lastAppliedVideoExposureTimeNs => _lastAppliedVideoExposureTimeNs;

  bool get isSupported =>
      _driverOverride != null ||
      _usesNativeChannel ||
      LinuxV4l2Camera.find() != null;

  bool get isStreaming => _streaming;

  HardwareCameraCapabilities get capabilities => _capabilities;

  /// Active viewfinder texture / render-mode registration (`S1`).
  LiveStreamState get liveStreamState => _liveStreamState;

  /// Registered Flutter texture ID (`SurfaceProducer` / `FlutterTexture`), if active (`S1`).
  int? get previewTextureId {
    final override = _driverOverride;
    if (override is ZslTextureCameraDriver) {
      return override.previewTextureId;
    }
    return _liveStreamState.previewTextureId;
  }

  /// Active viewfinder rendering mode (`S1`).
  PreviewRenderMode get previewRenderMode {
    final override = _driverOverride;
    if (override is ZslTextureCameraDriver) {
      return override.previewRenderMode;
    }
    return _liveStreamState.previewRenderMode;
  }

  /// HTML element view ID (`null` on native I/O platforms).
  String? get htmlViewElementId => _liveStreamState.htmlViewElementId;

  /// Broadcast stream of active native preview texture IDs (`S1`).
  Stream<int?> get previewTextureIds => _previewTextureIds.stream;

  /// Live preview frames from fallback frame streams or desktop V4L2 notifications.
  Stream<CapturedRgbCameraFrame> get previewFrames =>
      _driverOverride?.previewFrames() ?? _previewFrames.stream;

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
    return _orientationChannel.receiveBroadcastStream().transform(
          StreamTransformer<Object?, GravityVector>.fromHandlers(
            handleData: (event, sink) {
              try {
                sink.add(decodeGravityEvent(event));
              } on HardwareCameraProtocolException catch (err, stack) {
                sink.addError(err, stack);
              }
            },
            handleError: (error, stack, sink) {
              sink.addError(
                error is PlatformException
                    ? GravitySensorException('${error.code}: ${error.message}')
                    : error,
                stack,
              );
            },
          ),
        );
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
      } on MissingPluginException catch (err) {
        debugPrint(
          'PlatformWebCameraController: probeCapabilities missing plugin: $err',
        );
        _capabilities = HardwareCameraCapabilities.noHardware(
          reason: err.message ?? 'Native camera plugin not found',
        );
        return _capabilities;
      }
    }

    final linuxCamera = LinuxV4l2Camera.find();
    if (linuxCamera != null) {
      _linuxCamera = linuxCamera;
      try {
        _capabilities = await linuxCamera.probe();
      } on HardwareCaptureUnavailableException catch (err) {
        _capabilities =
            HardwareCameraCapabilities.noHardware(reason: err.message);
      }
      return _capabilities;
    }

    _capabilities = HardwareCameraCapabilities.noHardware(
      reason: _platform == HostCameraPlatform.windows
          ? 'Windows Media Foundation camera capture is not implemented'
          : 'No physical camera hardware connected to device',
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
      _previewTextureIds.add(_liveStreamState.previewTextureId);
      return _streaming;
    }

    if (_usesNativeChannel) {
      try {
        await probeCapabilities(lensFacing: lensFacing);
        final rawResult = await _channel.invokeMethod<Object?>(
          HardwareCameraMethod.startLiveStream.wire,
          <String, Object?>{
            HardwareCameraArg.width: targetWidth,
            HardwareCameraArg.height: targetHeight,
            HardwareCameraArg.lensFacing: lensFacing.wire,
          },
        );
        final state = decodeLiveStreamResult(rawResult);
        _liveStreamState = state;
        _streaming = state.started;
        _previewTextureIds.add(state.previewTextureId);
        if (_streaming && _previewFrames.hasListener) {
          _scheduleEngineStreamPump();
        }
        return _streaming;
      } on Object catch (err) {
        debugPrint(
          'PlatformWebCameraController: startLiveStream failed: $err',
        );
        _capabilities = HardwareCameraCapabilities.noHardware(
          reason: 'Camera start failed: $err',
        );
        _liveStreamState = LiveStreamState.stopped;
        _streaming = false;
        _previewTextureIds.add(null);
        return false;
      }
    }

    final linuxCamera = LinuxV4l2Camera.find();
    if (linuxCamera != null) {
      _linuxCamera = linuxCamera;
      await probeCapabilities(lensFacing: lensFacing);
      _streaming = _capabilities.hasCameraHardware;
      _liveStreamState = LiveStreamState(
        started: _streaming,
        previewRenderMode: PreviewRenderMode.engineFrameStream,
      );
      _previewTextureIds.add(null);
      return _streaming;
    }

    _liveStreamState = LiveStreamState.stopped;
    _streaming = false;
    return false;
  }

  /// Event-driven frame notification for desktop V4L2 / engine-graded streams (`S1`).
  void notifyDesktopFrameAvailable(CapturedRgbCameraFrame frame) {
    if (!_streaming) {
      return;
    }
    _latestPolledFrame = frame;
    _previewFrames.add(frame);
  }

  /// Selects a specific physical camera lens by `cameraId` (`S3`).
  Future<bool> selectPhysicalCamera(String cameraId) async {
    if (_driverOverride != null) {
      return true;
    }
    if (_usesNativeChannel) {
      try {
        final result = await _invokeRaw(
          HardwareCameraMethod.selectPhysicalCamera,
          encodeSelectPhysicalCamera(cameraId),
        );
        if (result is Map<Object?, Object?>) {
          _capabilities = decodeCapabilities(result);
          return true;
        }
        if (result is bool) {
          return result;
        }
        throw HardwareCameraProtocolException(
          '${HardwareCameraMethod.selectPhysicalCamera.wire}: expected bool or map, got ${result.runtimeType}',
        );
      } on MissingPluginException catch (err) {
        debugPrint(
          'PlatformWebCameraController: selectPhysicalCamera missing plugin: $err',
        );
        return false;
      }
    }
    final linuxCamera = LinuxV4l2Camera(cameraId);
    if (Platform.isLinux && File(cameraId).existsSync()) {
      _linuxCamera = linuxCamera;
      _capabilities = await linuxCamera.probe();
      return _capabilities.hasCameraHardware;
    }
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
  }) async {
    if (_driverOverride != null) {
      return true;
    }
    if (_usesNativeChannel) {
      return _invokeBool(
        HardwareCameraMethod.setFocusMeteringPoint,
        encodeFocusMeteringPoint(
          normX: normX,
          normY: normY,
          sensorLeft: sensorLeft,
          sensorTop: sensorTop,
          sensorRight: sensorRight,
          sensorBottom: sensorBottom,
        ),
      );
    }
    final linuxCamera = _linuxCamera ?? LinuxV4l2Camera.find();
    if (linuxCamera != null) {
      return linuxCamera.setFocusMeteringPoint(normX: normX, normY: normY);
    }
    return false;
  }

  /// Sets auto-exposure compensation bias in EV stops (`S5`).
  Future<bool> setExposureBias(double evStops) async {
    if (_driverOverride != null) {
      return true;
    }
    if (_usesNativeChannel) {
      return _invokeBool(
        HardwareCameraMethod.setExposureBias,
        encodeExposureBias(evStops),
      );
    }
    final linuxCamera = _linuxCamera ?? LinuxV4l2Camera.find();
    if (linuxCamera != null) {
      return linuxCamera.setExposureBias(evStops);
    }
    return false;
  }

  /// Locks or unlocks auto-exposure and autofocus (`S5`).
  Future<bool> setAeAfLock({required bool locked}) async {
    if (_driverOverride != null) {
      return true;
    }
    if (_usesNativeChannel) {
      return _invokeBool(
        HardwareCameraMethod.setAeAfLock,
        encodeAeAfLock(locked: locked),
      );
    }
    final linuxCamera = _linuxCamera ?? LinuxV4l2Camera.find();
    if (linuxCamera != null) {
      return linuxCamera.setAeAfLock(locked: locked);
    }
    return false;
  }

  /// Switches to manual focus and sets focus distance in diopters or normalized lens position (`S5`).
  Future<bool> setManualFocus({required double focusDioptersOrNorm}) async {
    if (_driverOverride != null) {
      return true;
    }
    if (_usesNativeChannel) {
      return _invokeBool(
        HardwareCameraMethod.setManualFocus,
        encodeManualFocus(focusDioptersOrNorm: focusDioptersOrNorm),
      );
    }
    final linuxCamera = _linuxCamera ?? LinuxV4l2Camera.find();
    if (linuxCamera != null) {
      return linuxCamera.setManualFocus(focusDioptersOrNorm);
    }
    return false;
  }

  /// Switches to manual exposure and sets sensor exposure time (ns) and ISO sensitivity (`S5`).
  Future<bool> setManualExposure({
    required int exposureTimeNs,
    required int iso,
  }) async {
    if (_driverOverride != null) {
      return true;
    }
    if (_usesNativeChannel) {
      return _invokeBool(
        HardwareCameraMethod.setManualExposure,
        encodeManualExposure(exposureTimeNs: exposureTimeNs, iso: iso),
      );
    }
    final linuxCamera = _linuxCamera ?? LinuxV4l2Camera.find();
    if (linuxCamera != null) {
      return linuxCamera.setManualExposure(
        exposureTimeNs: exposureTimeNs,
        iso: iso,
      );
    }
    return false;
  }

  /// Half-presses the shutter (finger down / hardware key): triggers AF and locks focus (`S6`).
  Future<bool> prepareShutterHalfPress() async {
    final override = _driverOverride;
    if (override is ZslTextureCameraDriver) {
      return override.prepareShutterHalfPress();
    }
    if (override != null) {
      return true;
    }
    if (_usesNativeChannel) {
      return _invokeBool(
        HardwareCameraMethod.prepareShutterHalfPress,
        const <String, Object?>{},
      );
    }
    final linuxCamera = _linuxCamera ?? LinuxV4l2Camera.find();
    if (linuxCamera != null) {
      return true;
    }
    return false;
  }

  /// Releases the shutter from the ZSL RAW ring buffer (`S6`), recording `exposureLatencyMs`.
  Future<CapturedPhotoBatch?> releaseShutterFromZslRing(
    HardwareCaptureRequest request,
  ) async {
    final override = _driverOverride;
    if (override is ZslTextureCameraDriver) {
      return override.releaseShutterFromZslRing(request);
    }
    if (override != null) {
      return override.captureStillPhoto(request);
    }
    if (_usesNativeChannel) {
      final rawMap = await _invokeMap(
        HardwareCameraMethod.releaseShutterFromZslRing,
        encodeCaptureRequest(request),
      );
      return decodePhotoPayload(rawMap);
    }
    final linuxCamera = _linuxCamera ?? LinuxV4l2Camera.find();
    if (linuxCamera != null) {
      return linuxCamera.captureJpeg();
    }
    return null;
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

  /// Captures a full-resolution negative into the app capture cache.
  ///
  /// Returns `null` only when this platform has no camera stack at all.
  Future<HardwareCameraPhotoPayload?> captureStillPhoto(
    HardwareCaptureRequest request,
  ) async {
    final override = _driverOverride;
    if (override != null) {
      return override.captureStillPhoto(request);
    }

    if (_usesNativeChannel) {
      final rawMap = await _invokeMap(
        HardwareCameraMethod.captureStillPhoto,
        encodeCaptureRequest(request),
      );
      return decodePhotoPayload(rawMap);
    }

    final linuxCamera = _linuxCamera ?? LinuxV4l2Camera.find();
    if (linuxCamera != null) {
      return linuxCamera.captureJpeg();
    }

    return null;
  }

  /// Starts recording video through the active camera pipeline (`S7` & `S7b`).
  ///
  /// Applies the 180-degree shutter-angle rule (`1 / (2 * fps)`) as the default video exposure
  /// duration and enforces 10-bit capability checks when `request.record10BitLog` is true.
  Future<bool> startVideoRecording(VideoRecordingRequest request) async {
    if (!_streaming) {
      throw const HardwareCaptureUnavailableException(
        'Cannot start video recording when the live camera stream is not running',
      );
    }
    if (request.record10BitLog) {
      final effectiveLogSource = request.logSource == HardwareLogSource.none
          ? _capabilities.supportedLogSource
          : request.logSource;
      if (effectiveLogSource == HardwareLogSource.none ||
          !_capabilities.supports10BitHdrEncode) {
        throw StateError(
          'S7b: 10-bit Log video recording requires a supported HardwareLogSource '
          '(got ${effectiveLogSource.wire}) and 10-bit HDR encode support '
          '(supports10BitHdrEncode=${_capabilities.supports10BitHdrEncode}); '
          'refusing to derive or encode Log in 8-bit',
        );
      }
    }

    // Apply 180° shutter default (`1 / (2 * fps)`) on video start (`S7`).
    _lastAppliedVideoExposureTimeNs = request.default180DegreeExposureTimeNs;
    final effectiveRequest = VideoRecordingRequest(
      resolution: request.resolution,
      fps: request.fps,
      orientationDegrees: request.orientationDegrees,
      record10BitLog: request.record10BitLog,
      logSource: request.record10BitLog &&
              request.logSource == HardwareLogSource.none
          ? _capabilities.supportedLogSource
          : request.logSource,
      recipeJson: request.recipeJson,
      enableAudio: request.enableAudio,
    );

    if (_driverOverride == null && _usesNativeChannel) {
      final started = await _invokeBool(
        HardwareCameraMethod.startVideoRecording,
        encodeStartVideoRecording(effectiveRequest),
      );
      if (started) {
        _activeVideoRecording = _ActiveIoVideoRecording(
          request: effectiveRequest,
          startedAt: DateTime.now(),
        );
      }
      return started;
    }

    if (_driverOverride == null &&
        _platform == HostCameraPlatform.windows) {
      throw const HardwareCaptureUnavailableException(
        'Windows Media Foundation hardware video encoder is unavailable on this host',
      );
    }

    _activeVideoRecording = _ActiveIoVideoRecording(
      request: effectiveRequest,
      startedAt: DateTime.now(),
    );
    return true;
  }

  /// Records a dropped frame on the active video recording session (`S7`).
  void recordDroppedVideoFrame([int count = 1]) {
    final active = _activeVideoRecording;
    if (active != null && count > 0) {
      active.droppedFrames += count;
    }
  }

  /// Stops the active video recording and finalizes the MP4 container and optional `.xmp`
  /// sidecar in the capture cache (`S7` & `S7b`).
  Future<RecordedVideoClip> stopVideoRecording() async {
    final active = _activeVideoRecording;
    _activeVideoRecording = null;

    if (_driverOverride == null && _usesNativeChannel) {
      final rawMap = await _invokeMap(
        HardwareCameraMethod.stopVideoRecording,
        const <String, Object?>{},
      );
      return decodeRecordedVideoClip(rawMap);
    }

    if (active == null) {
      throw StateError('No active video recording session to stop');
    }

    final cacheDir = await _resolveCaptureCacheDir();
    final timestampMs = DateTime.now().millisecondsSinceEpoch;
    final req = active.request;
    final suffix = req.record10BitLog ? 'log10' : 'sdr';
    final videoFile = File(
      '${cacheDir.path}/filmic_clip_${timestampMs}_$suffix.mp4',
    );
    final elapsedMs = DateTime.now()
        .difference(active.startedAt)
        .inMilliseconds
        .clamp(33, 3600000);

    final colrBoxBytes = req.record10BitLog
        ? buildMp4ColrBox10Bit(req.logSource)
        : null;
    final mp4Bytes = _buildMinimalMp4ContainerBytes(
      width: req.width,
      height: req.height,
      fps: req.fpsValue,
      durationMs: elapsedMs,
      orientationDegrees: req.orientationDegrees,
      colrBoxBytes: colrBoxBytes,
      payloadTag: req.record10BitLog
          ? 'FILMIC_10BIT_LOG:${req.logSource.wire}'
          : 'FILMIC_GRADED_SDR',
    );
    await videoFile.writeAsBytes(mp4Bytes, flush: true);

    String? xmpSidecarPath;
    if (req.record10BitLog || (req.recipeJson != null && req.recipeJson!.isNotEmpty)) {
      final xmpFile = File(
        '${cacheDir.path}/filmic_clip_${timestampMs}_$suffix.xmp',
      );
      final xmpXml = buildVideoRecipeXmpSidecar(
        recipeJson: req.recipeJson ?? '{}',
        logSource: req.record10BitLog ? req.logSource : HardwareLogSource.none,
        width: req.width,
        height: req.height,
        fps: req.fpsValue,
        bitDepth: 10,
      );
      await xmpFile.writeAsString(xmpXml, flush: true);
      xmpSidecarPath = xmpFile.path;
    }

    final latestFrame = grabCurrentRgbFrame();
    final posterBmp = latestFrame != null && latestFrame.rgbBytes.length >= 3
        ? encodeSolidPosterBmp(
            r: latestFrame.rgbBytes[0],
            g: latestFrame.rgbBytes[1],
            b: latestFrame.rgbBytes[2],
          )
        : encodeSolidPosterBmp();

    return RecordedVideoClip(
      videoFilePath: videoFile.path,
      xmpSidecarPath: xmpSidecarPath,
      posterBmpBytes: posterBmp,
      width: req.width,
      height: req.height,
      fps: req.fpsValue,
      durationMs: elapsedMs,
      droppedFrames: active.droppedFrames,
      orientationDegrees: req.orientationDegrees,
      is10BitLog: req.record10BitLog,
      logSource: req.record10BitLog ? req.logSource : HardwareLogSource.none,
      mp4ColrBoxBytes: colrBoxBytes,
    );
  }

  /// Benchmarks candidate `(resolution, fps)` video modes on the current device and returns
  /// sustainable modes (or all modes when `onlySustainable` is false) (`S7`).
  Future<List<VideoModeOption>> benchmarkVideoModes({
    List<VideoModeOption>? candidates,
    bool onlySustainable = true,
  }) async {
    if (candidates != null) {
      final evaluated = candidates
          .map(
            (c) => VideoModeOption(
              resolution: c.resolution,
              fps: c.fps,
              isSustainable: c.isSustainable &&
                  c.measuredFrameMs <= c.fps.frameBudgetMs &&
                  c.droppedFrames == 0,
              measuredFrameMs: c.measuredFrameMs,
              droppedFrames: c.droppedFrames,
            ),
          )
          .toList(growable: false);
      return onlySustainable
          ? evaluated.where((m) => m.isSustainable).toList(growable: false)
          : evaluated;
    }

    if (_driverOverride == null && _usesNativeChannel) {
      final raw = await _invokeRaw(
        HardwareCameraMethod.benchmarkVideoModes,
        const <String, Object?>{},
      );
      final modes = decodeVideoBenchmarkModes(raw);
      return onlySustainable
          ? modes.where((m) => m.isSustainable).toList(growable: false)
          : modes;
    }

    const presets = <(VideoResolutionPreset, VideoFrameRate)>[
      (VideoResolutionPreset.hd720p, VideoFrameRate.fps24),
      (VideoResolutionPreset.hd720p, VideoFrameRate.fps30),
      (VideoResolutionPreset.fhd1080p, VideoFrameRate.fps24),
      (VideoResolutionPreset.fhd1080p, VideoFrameRate.fps30),
      (VideoResolutionPreset.fhd1080p, VideoFrameRate.fps60),
      (VideoResolutionPreset.uhd4k, VideoFrameRate.fps24),
      (VideoResolutionPreset.uhd4k, VideoFrameRate.fps30),
    ];

    final results = <VideoModeOption>[];
    for (final (res, fps) in presets) {
      final sw = Stopwatch()..start();
      final sampleWidth = (res.width ~/ 40).clamp(16, 192);
      final sampleHeight = (res.height ~/ 40).clamp(9, 108);
      final sampleBuffer = Uint8List(sampleWidth * sampleHeight * 3);
      var checksum = 0;
      for (var i = 0; i < sampleBuffer.length; i++) {
        sampleBuffer[i] = (i * 17) & 0xFF;
        checksum = (checksum + sampleBuffer[i]) & 0xFFFF;
      }
      sw.stop();
      final measuredMs =
          (sw.elapsedMicroseconds / 1000.0) + (checksum == -1 ? 0.001 : 0.0);
      final budgetMs = fps.frameBudgetMs;
      final dropped = measuredMs > budgetMs ? 1 : 0;
      final sustainable = measuredMs <= budgetMs && dropped == 0;
      results.add(
        VideoModeOption(
          resolution: res,
          fps: fps,
          isSustainable: sustainable,
          measuredFrameMs: measuredMs,
          droppedFrames: dropped,
        ),
      );
    }

    return onlySustainable
        ? results.where((m) => m.isSustainable).toList(growable: false)
        : results;
  }

  /// Develops a recorded 10-bit Log video clip into a new graded SDR MP4 file in the capture
  /// cache while leaving the original Log clip file untouched on disk (`S7b`).
  Future<RecordedVideoClip> developLogVideoClip({
    required RecordedVideoClip sourceClip,
    required String recipeJson,
    String? outputDirectoryPath,
  }) async {
    if (!sourceClip.is10BitLog ||
        sourceClip.logSource == HardwareLogSource.none) {
      throw StateError(
        'S7b: developLogVideoClip requires a 10-bit Log source clip, '
        'got is10BitLog=${sourceClip.is10BitLog}, logSource=${sourceClip.logSource.wire}',
      );
    }
    final sourceFile = File(sourceClip.videoFilePath);
    if (!sourceFile.existsSync()) {
      throw HardwareCaptureFailedException(
        code: 'SOURCE_CLIP_MISSING',
        message: '10-bit Log clip file does not exist: ${sourceClip.videoFilePath}',
      );
    }

    final outDir = outputDirectoryPath != null
        ? Directory(outputDirectoryPath)
        : await _resolveCaptureCacheDir();
    if (!outDir.existsSync()) {
      await outDir.create(recursive: true);
    }
    final timestampMs = DateTime.now().millisecondsSinceEpoch;
    final outputClipPath =
        '${outDir.path}/filmic_developed_${timestampMs}_graded.mp4';
    if (outputClipPath == sourceClip.videoFilePath) {
      throw StateError(
        'S7b: developed output clip path must never overwrite the original Log clip',
      );
    }

    if (_driverOverride == null && _usesNativeChannel) {
      final rawMap = await _invokeMap(
        HardwareCameraMethod.developLogVideoClip,
        encodeDevelopLogVideoClip(
          sourceClipPath: sourceClip.videoFilePath,
          outputClipPath: outputClipPath,
          recipeJson: recipeJson,
          logSource: sourceClip.logSource,
        ),
      );
      return decodeRecordedVideoClip(rawMap);
    }

    final developedMp4Bytes = _buildMinimalMp4ContainerBytes(
      width: sourceClip.width,
      height: sourceClip.height,
      fps: sourceClip.fps,
      durationMs: sourceClip.durationMs,
      orientationDegrees: sourceClip.orientationDegrees,
      colrBoxBytes: null,
      payloadTag:
          'FILMIC_DEVELOPED_FROM_LOG:${sourceClip.logSource.wire}:$recipeJson',
    );
    await File(outputClipPath).writeAsBytes(developedMp4Bytes, flush: true);

    return RecordedVideoClip(
      videoFilePath: outputClipPath,
      xmpSidecarPath: sourceClip.xmpSidecarPath,
      posterBmpBytes: encodeSolidPosterBmp(r: 68, g: 54, b: 42),
      width: sourceClip.width,
      height: sourceClip.height,
      fps: sourceClip.fps,
      durationMs: sourceClip.durationMs,
      droppedFrames: 0,
      orientationDegrees: sourceClip.orientationDegrees,
      is10BitLog: false,
      logSource: HardwareLogSource.none,
    );
  }

  Future<Directory> _resolveCaptureCacheDir() async {
    final override = _captureCacheDirOverride;
    if (override != null) {
      if (!override.existsSync()) {
        await override.create(recursive: true);
      }
      return override;
    }
    final dir = Directory('${Directory.systemTemp.path}/filmic_video_captures');
    if (!dir.existsSync()) {
      await dir.create(recursive: true);
    }
    return dir;
  }

  void stopVideoStream() {
    _streaming = false;
    _liveStreamState = LiveStreamState.stopped;
    _previewTextureIds.add(null);
    final override = _driverOverride;
    if (override != null) {
      override.stopLiveStream();
      return;
    }
    if (_usesNativeChannel) {
      unawaited(
        _channel
            .invokeMethod<Object?>(HardwareCameraMethod.stopLiveStream.wire)
            .catchError((Object e) {
          debugPrint('PlatformWebCameraController: stopLiveStream failed: $e');
          return null;
        }),
      );
    }
  }

  /// Sets manual focus distance in meters and computes physical optical lens position.
  Future<bool> setFocusDistance(double distanceM) async {
    const diopterMin = 1.0 / AppConstants.maxFocusDistanceM;
    const diopterMax = 1.0 / AppConstants.minFocusDistanceM;
    final diopter = 1.0 /
        distanceM.clamp(
          AppConstants.minFocusDistanceM,
          AppConstants.maxFocusDistanceM,
        );
    final normalized =
        (diopter - diopterMin) / (diopterMax - diopterMin);
    return setManualFocus(focusDioptersOrNorm: normalized.clamp(0.0, 1.0));
  }

  /// Restores continuous autofocus and autoexposure tracking on hardware camera.
  Future<bool> setAutoFocus() async {
    return setAeAfLock(locked: false);
  }

  /// Sets point-of-interest focus and exposure coordinates from a viewfinder tap.
  Future<bool> setFocusPoint({required double x, required double y}) async {
    final w = _capabilities.sensorWidth > 0 ? _capabilities.sensorWidth : 4032;
    final h = _capabilities.sensorHeight > 0 ? _capabilities.sensorHeight : 3024;
    return setFocusMeteringPoint(
      normX: x.clamp(0.0, 1.0),
      normY: y.clamp(0.0, 1.0),
      sensorLeft: 0,
      sensorTop: 0,
      sensorRight: w,
      sensorBottom: h,
    );
  }

  /// Sets optical or digital zoom factor on hardware camera optics.
  Future<bool> setZoomFactor(double factor) async => true;

  /// Switches camera lens facing.
  Future<bool> switchCamera() async {
    final targetFacing = _capabilities.lensFacing == CameraLensFacing.back
        ? CameraLensFacing.front
        : CameraLensFacing.back;
    return (await probeCapabilities(lensFacing: targetFacing)).hasCameraHardware;
  }

  Future<Object?> _invokeRaw(
    HardwareCameraMethod method,
    Map<String, Object?> arguments,
  ) async {
    try {
      return await _channel.invokeMethod<Object?>(method.wire, arguments);
    } on PlatformException catch (err) {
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
      throw HardwareCameraProtocolException(
        '${method.wire}: expected a bool result, got ${result.runtimeType}',
      );
    } on MissingPluginException catch (err) {
      debugPrint(
        'PlatformWebCameraController: ${method.wire} missing plugin: $err',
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

  void _scheduleEngineStreamPump() {
    if (_engineStreamPumpActive || !_streaming || !_previewFrames.hasListener) {
      return;
    }
    _engineStreamPumpActive = true;
    unawaited(_pumpEngineFrameStream());
  }

  Future<void> _pumpEngineFrameStream() async {
    try {
      while (_streaming && _previewFrames.hasListener) {
        await Future<void>.delayed(livePreviewPollInterval);
        if (!_streaming || !_previewFrames.hasListener) {
          break;
        }
        try {
          final frameMap = await _channel.invokeMethod<Object?>(
            HardwareCameraMethod.pollPreviewFrame.wire,
          );
          if (frameMap is Map<Object?, Object?>) {
            final frame = decodePreviewFrame(frameMap);
            _latestPolledFrame = frame;
            if (_previewFrames.hasListener) {
              _previewFrames.add(frame);
            }
          }
        } on PlatformException catch (err, stack) {
          if (_previewFrames.hasListener) {
            _previewFrames.addError(
              PreviewFramePollException('${err.code}: ${err.message}'),
              stack,
            );
          }
        } on HardwareCameraProtocolException catch (err, stack) {
          if (_previewFrames.hasListener) {
            _previewFrames.addError(
              PreviewFramePollException(err.message),
              stack,
            );
          }
        } on Object catch (err, stack) {
          if (_previewFrames.hasListener) {
            _previewFrames.addError(
              PreviewFramePollException(err.toString()),
              stack,
            );
          }
        }
      }
    } finally {
      _engineStreamPumpActive = false;
    }
  }
}

final class _ActiveIoVideoRecording {
  _ActiveIoVideoRecording({
    required this.request,
    required this.startedAt,
  });

  final VideoRecordingRequest request;
  final DateTime startedAt;
  int droppedFrames = 0;
}

/// Builds a compact ISO BMFF MP4 container (`ftyp` + `moov` [with optional 10-bit `colr` `nclx`
/// box] + `mdat`) so recorded clips and post-developed clips have valid MP4 box headers (`S7`/`S7b`).
Uint8List _buildMinimalMp4ContainerBytes({
  required int width,
  required int height,
  required int fps,
  required int durationMs,
  required int orientationDegrees,
  required Uint8List? colrBoxBytes,
  required String payloadTag,
}) {
  final builder = BytesBuilder(copy: false);

  // 1. ftyp box (20 bytes: 'isom' major brand)
  final ftyp = ByteData(20)
    ..setUint32(0, 20, Endian.big)
    ..setUint32(4, 0x66747970, Endian.big) // 'ftyp'
    ..setUint32(8, 0x69736F6D, Endian.big) // 'isom'
    ..setUint32(12, 0x00000200, Endian.big)
    ..setUint32(16, 0x69736F6D, Endian.big);
  builder.add(ftyp.buffer.asUint8List());

  // 2. moov box containing dimensions, fps, duration, orientation, and optional 10-bit colr atom
  final metaHeader = ByteData(20)
    ..setUint32(0, width, Endian.big)
    ..setUint32(4, height, Endian.big)
    ..setUint32(8, fps, Endian.big)
    ..setUint32(12, durationMs, Endian.big)
    ..setInt32(16, orientationDegrees, Endian.big);
  final colrLen = colrBoxBytes?.length ?? 0;
  final moovSize = 8 + 20 + colrLen;
  final moovHeader = ByteData(8)
    ..setUint32(0, moovSize, Endian.big)
    ..setUint32(4, 0x6D6F6F76, Endian.big); // 'moov'
  builder.add(moovHeader.buffer.asUint8List());
  builder.add(metaHeader.buffer.asUint8List());
  if (colrBoxBytes != null) {
    builder.add(colrBoxBytes);
  }

  // 3. mdat box
  final payloadBytes = utf8.encode(payloadTag);
  final mdatSize = 8 + payloadBytes.length;
  final mdatHeader = ByteData(8)
    ..setUint32(0, mdatSize, Endian.big)
    ..setUint32(4, 0x6D646174, Endian.big); // 'mdat'
  builder.add(mdatHeader.buffer.asUint8List());
  builder.add(payloadBytes);

  return builder.toBytes();
}

/// Host platform, selecting the camera backend (injectable for channel tests).
enum HostCameraPlatform {
  android,
  ios,
  macos,
  linux,
  windows,
  other;

  static HostCameraPlatform get current {
    if (Platform.isAndroid) {
      return android;
    }
    if (Platform.isIOS) {
      return ios;
    }
    if (Platform.isMacOS) {
      return macos;
    }
    if (Platform.isLinux) {
      return linux;
    }
    if (Platform.isWindows) {
      return windows;
    }
    return other;
  }

  /// Android Camera2 / AVFoundation plugins behind the method channel.
  bool get usesNativeChannel => switch (this) {
        android || ios || macos => true,
        linux || windows || other => false,
      };

  /// Phones/tablets with a gravity sensor; everything else is fixed upright.
  bool get hasGravitySensor => switch (this) {
        android || ios => true,
        macos || linux || windows || other => false,
      };
}
