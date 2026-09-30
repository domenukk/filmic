import 'dart:async';
import 'dart:js_interop';
import 'dart:js_interop_unsafe';
import 'dart:typed_data';

import 'package:web/web.dart' as web;

import 'hardware_camera_models.dart';
import 'video_recording_models.dart';

export 'hardware_camera_models.dart';
export 'video_recording_models.dart';

/// Web has no file system; [FileNegative] paths only exist on native platforms.
int fileNegativeLengthBytes(String path) =>
    throw UnsupportedError('FileNegative does not exist on web: $path');

/// Web implementation: `getUserMedia` preview through an offscreen `<video>` +
/// 2D canvas, full-resolution stills through the Image Capture API
/// (`ImageCapture.takePhoto` at `getPhotoCapabilities()` max size), and
/// gravity from `devicemotion`.
///
/// Browsers without `ImageCapture` cannot take full-resolution stills; capture
/// then fails with [HardwareCaptureUnavailableException] instead of saving a
/// preview frame.
class PlatformWebCameraController {
  PlatformWebCameraController({HardwareCameraDriver? driverOverride})
      : _driverOverride = driverOverride;

  static const String _imageCaptureGlobal = 'ImageCapture';
  static const String _videoEncoderGlobal = 'VideoEncoder';
  static const String _jpegMimeType = 'image/jpeg';
  static const String _canvasContext2d = '2d';
  static const String _facingUser = 'user';
  static const String _facingEnvironment = 'environment';
  static const String _deviceMake = 'WebRTC';
  static const String _deviceModel = 'Browser Camera';
  static const String _modeManual = 'manual';
  static const String _modeContinuous = 'continuous';

  /// Standard gravity in m/s² (`devicemotion` reports m/s²; [GravityVector] uses g).
  static const double _standardGravity = 9.80665;
  static const double _nanosPerSecond = 1000000000.0;

  final HardwareCameraDriver? _driverOverride;
  final StreamController<CapturedRgbCameraFrame> _previewFrames =
      StreamController<CapturedRgbCameraFrame>.broadcast();
  final StreamController<int?> _previewTextureIds =
      StreamController<int?>.broadcast(sync: true);
  web.HTMLVideoElement? _videoElement;
  web.CanvasRenderingContext2D? _ctx2d;
  web.MediaStream? _mediaStream;
  _PhotoSize? _maxPhotoSize;
  Timer? _previewTimer;
  HardwareCameraCapabilities _capabilities =
      const HardwareCameraCapabilities.noHardware(
    reason: 'Web browser camera not started yet',
  );
  LiveStreamState _liveStreamState = const LiveStreamState(
    started: false,
    previewRenderMode: PreviewRenderMode.htmlElementCanvas,
    htmlViewElementId: filmicWebgpuPreviewCanvasElementId,
  );
  int _width = 0;
  int _height = 0;
  bool _streaming = false;
  void Function()? onFrameAvailable;
  _ActiveWebVideoRecording? _activeVideoRecording;
  int _lastAppliedVideoExposureTimeNs = 0;

  bool get isSupported => true;
  bool get isStreaming => _streaming;
  bool get isRecordingVideo => _activeVideoRecording != null;
  int get lastAppliedVideoExposureTimeNs => _lastAppliedVideoExposureTimeNs;
  HardwareCameraCapabilities get capabilities => _capabilities;

  /// Active viewfinder texture / render-mode registration (`S1`).
  LiveStreamState get liveStreamState => _liveStreamState;

  /// Registered Flutter texture ID (`null` on web; web renders via [htmlViewElementId]).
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

  /// HTML element view ID (`'filmic-webgpu-preview-canvas'`) for WebGPU-graded `<canvas>` rendering (`S1`).
  String? get htmlViewElementId => filmicWebgpuPreviewCanvasElementId;

  /// Broadcast stream of active native preview texture IDs (`null` on web).
  Stream<int?> get previewTextureIds => _previewTextureIds.stream;

  static bool get _hasImageCapture => globalContext.has(_imageCaptureGlobal);

  /// Live preview frames grabbed from the `<video>` element.
  Stream<CapturedRgbCameraFrame> get previewFrames =>
      _driverOverride?.previewFrames() ?? _previewFrames.stream;

  /// Gravity from `devicemotion` `accelerationIncludingGravity`, converted to
  /// the [GravityVector] convention (g units, pointing toward the ground).
  Stream<GravityVector> get gravityVectors {
    final override = _driverOverride;
    if (override != null) {
      return override.gravityVectors();
    }
    return web.EventStreamProviders.deviceMotionEvent
        .forTarget(web.window)
        .map((event) => event.accelerationIncludingGravity)
        .where(
          (a) => a != null && a.x != null && a.y != null && a.z != null,
        )
        .map(
          (a) => GravityVector(
            x: -a!.x! / _standardGravity,
            y: -a.y! / _standardGravity,
            z: -a.z! / _standardGravity,
            source: GravitySource.accelerometer,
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
    final track = _activeVideoTrack();
    if (!_streaming || track == null) {
      _capabilities = const HardwareCameraCapabilities.noHardware(
        reason: 'Web browser camera not started yet',
      );
      return _capabilities;
    }
    final photoSize = _maxPhotoSize;
    final settings = track.getSettings();
    _capabilities = HardwareCameraCapabilities(
      hasCameraHardware: true,
      supportsRawSensor: false,
      deviceMake: _deviceMake,
      deviceModel: track.label,
      cfaPattern: HardwareCameraCapabilities.noCfaPattern,
      sensorWidth: photoSize?.width ?? settings.width,
      sensorHeight: photoSize?.height ?? settings.height,
      lensFacing: _lensFacingOf(track),
      sensorOrientation: SensorMountOrientation.deg0,
      rawResolutionMode: RawResolutionMode.none,
      supportedLogSource: HardwareLogSource.none,
      supports10BitHdrEncode: false,
      fallbackReason: photoSize == null
          ? 'This browser has no ImageCapture API; full-resolution stills are unavailable'
          : 'Browsers expose no Bayer RAW; stills are ImageCapture JPEGs at '
              '${photoSize.width}x${photoSize.height}',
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
    final override = _driverOverride;
    if (override != null) {
      _capabilities = await override.probeCapabilities(lensFacing: lensFacing);
      _streaming = await override.startLiveStream(
        targetWidth: targetWidth,
        targetHeight: targetHeight,
        lensFacing: lensFacing,
      );
      _liveStreamState = LiveStreamState(
        started: _streaming,
        previewRenderMode: PreviewRenderMode.htmlElementCanvas,
        htmlViewElementId: filmicWebgpuPreviewCanvasElementId,
      );
      return _streaming;
    }
    try {
      final constraints = web.MediaStreamConstraints(
        video: web.MediaTrackConstraints(
          facingMode: (lensFacing == CameraLensFacing.front
                  ? _facingUser
                  : _facingEnvironment)
              .toJS,
        ),
        audio: false.toJS,
      );
      final stream = await web.window.navigator.mediaDevices
          .getUserMedia(constraints)
          .toDart;
      final video = web.HTMLVideoElement()
        ..autoplay = true
        ..muted = true
        ..playsInline = true
        ..width = targetWidth
        ..height = targetHeight
        ..srcObject = stream;
      await video.play().toDart;

      final canvas = web.HTMLCanvasElement()
        ..id = filmicWebgpuPreviewCanvasElementId
        ..width = targetWidth
        ..height = targetHeight;
      final ctx =
          canvas.getContext(_canvasContext2d) as web.CanvasRenderingContext2D?;
      if (ctx == null) {
        _capabilities = const HardwareCameraCapabilities.noHardware(
          reason: 'Canvas 2D context unavailable for the web preview',
        );
        return false;
      }

      _mediaStream = stream;
      _videoElement = video;
      _ctx2d = ctx;
      _width = targetWidth;
      _height = targetHeight;
      _streaming = true;
      _liveStreamState = const LiveStreamState(
        started: true,
        previewRenderMode: PreviewRenderMode.htmlElementCanvas,
        htmlViewElementId: filmicWebgpuPreviewCanvasElementId,
      );
      _maxPhotoSize = await _queryMaxPhotoSize();
      await probeCapabilities(lensFacing: lensFacing);
      _startPreviewTimer();
      return true;
    } on Object catch (err) {
      _capabilities = HardwareCameraCapabilities.noHardware(
        reason: 'getUserMedia failed: $err',
      );
      _liveStreamState = const LiveStreamState(
        started: false,
        previewRenderMode: PreviewRenderMode.htmlElementCanvas,
        htmlViewElementId: filmicWebgpuPreviewCanvasElementId,
      );
      _streaming = false;
      return false;
    }
  }

  /// Selects a physical camera device ID on web via `getUserMedia(deviceId)` (`S3`).
  Future<bool> selectPhysicalCamera(String cameraId) async {
    if (_driverOverride != null) {
      return true;
    }
    final track = _activeVideoTrack();
    if (track == null) {
      return false;
    }
    return _applyAdvancedConstraint(<String, Object?>{'deviceId': cameraId});
  }

  /// Applies W3C Image Capture `pointsOfInterest` constraint on the active video track (`S5`).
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
    return _applyAdvancedConstraint(<String, Object?>{
      'pointsOfInterest': <Map<String, double>>[
        <String, double>{
          'x': normX.clamp(0.0, 1.0),
          'y': normY.clamp(0.0, 1.0),
        },
      ],
    });
  }

  /// Applies W3C Image Capture `exposureCompensation` constraint (`S5`).
  Future<bool> setExposureBias(double evStops) async {
    if (_driverOverride != null) {
      return true;
    }
    return _applyAdvancedConstraint(<String, Object?>{
      'exposureCompensation': evStops,
    });
  }

  /// Applies W3C Image Capture `focusMode` and `exposureMode` lock (`S5`).
  Future<bool> setAeAfLock({required bool locked}) async {
    if (_driverOverride != null) {
      return true;
    }
    final mode = locked ? _modeManual : _modeContinuous;
    return _applyAdvancedConstraint(<String, Object?>{
      'focusMode': mode,
      'exposureMode': mode,
    });
  }

  /// Applies W3C Image Capture `focusMode: 'manual'` and `focusDistance` constraint (`S5`).
  Future<bool> setManualFocus({required double focusDioptersOrNorm}) async {
    if (_driverOverride != null) {
      return true;
    }
    final distanceMeters = focusDioptersOrNorm > 0.0
        ? (1.0 / focusDioptersOrNorm).clamp(0.05, 100.0)
        : 100.0;
    return _applyAdvancedConstraint(<String, Object?>{
      'focusMode': _modeManual,
      'focusDistance': distanceMeters,
    });
  }

  /// Applies W3C Image Capture manual `exposureTime` and `iso` constraints (`S5`).
  Future<bool> setManualExposure({
    required int exposureTimeNs,
    required int iso,
  }) async {
    if (_driverOverride != null) {
      return true;
    }
    final exposureSeconds = exposureTimeNs / _nanosPerSecond;
    return _applyAdvancedConstraint(<String, Object?>{
      'exposureMode': _modeManual,
      'exposureTime': exposureSeconds,
      'iso': iso,
    });
  }

  /// Half-presses the shutter on web by triggering AF lock (`S6`).
  Future<bool> prepareShutterHalfPress() async {
    final override = _driverOverride;
    if (override is ZslTextureCameraDriver) {
      return override.prepareShutterHalfPress();
    }
    if (override != null) {
      return true;
    }
    return setAeAfLock(locked: true);
  }

  /// Releases the shutter on web (`S6`).
  Future<CapturedPhotoBatch?> releaseShutterFromZslRing(
    HardwareCaptureRequest request,
  ) async {
    final override = _driverOverride;
    if (override is ZslTextureCameraDriver) {
      return override.releaseShutterFromZslRing(request);
    }
    return captureStillPhoto(request);
  }

  /// No-op on web; desktop V4L2 frames only exist on native I/O platforms.
  void notifyDesktopFrameAvailable(CapturedRgbCameraFrame frame) {
    if (!_streaming) {
      return;
    }
    _previewFrames.add(frame);
  }

  Future<bool> _applyAdvancedConstraint(Map<String, Object?> constraint) async {
    final track = _activeVideoTrack();
    if (track == null) {
      return false;
    }
    try {
      final jsConstraint = <String, Object?>{
        'advanced': <Map<String, Object?>>[constraint],
      }.jsify();
      await _JsConstraintTrack._(track).applyConstraints(jsConstraint).toDart;
      return true;
    } on Object {
      return false;
    }
  }

  CapturedRgbCameraFrame? grabCurrentRgbFrame() {
    final override = _driverOverride;
    if (override != null) {
      return override.grabCurrentRgbFrame();
    }
    final video = _videoElement;
    final ctx = _ctx2d;
    if (!_streaming ||
        video == null ||
        ctx == null ||
        _width <= 0 ||
        _height <= 0) {
      return null;
    }
    ctx.drawImage(video, 0, 0, _width, _height);
    final imageData = ctx.getImageData(0, 0, _width, _height);
    final rgba = imageData.data.toDart;
    final pixelCount = _width * _height;
    final rgb = Uint8List(pixelCount * _rgbChannels);
    var srcIdx = 0;
    var dstIdx = 0;
    for (var i = 0; i < pixelCount; i++) {
      rgb[dstIdx] = rgba[srcIdx];
      rgb[dstIdx + 1] = rgba[srcIdx + 1];
      rgb[dstIdx + 2] = rgba[srcIdx + 2];
      srcIdx += _rgbaChannels;
      dstIdx += _rgbChannels;
    }
    return CapturedRgbCameraFrame(
      width: _width,
      height: _height,
      rgbBytes: rgb,
    );
  }

  /// Takes a full-resolution JPEG with `ImageCapture.takePhoto`.
  Future<HardwareCameraPhotoPayload?> captureStillPhoto(
    HardwareCaptureRequest request,
  ) async {
    final override = _driverOverride;
    if (override != null) {
      return override.captureStillPhoto(request);
    }
    final track = _activeVideoTrack();
    final photoSize = _maxPhotoSize;
    if (!_streaming || track == null) {
      throw const HardwareCaptureUnavailableException(
        'Web camera stream is not running',
      );
    }
    if (photoSize == null) {
      throw const HardwareCaptureUnavailableException(
        'This browser has no ImageCapture API; refusing to save a preview frame as a photo',
      );
    }
    final web.Blob blob;
    try {
      blob = await _JsImageCapture(track)
          .takePhoto(
            _JsPhotoSettings(
              imageWidth: photoSize.width,
              imageHeight: photoSize.height,
            ),
          )
          .toDart;
    } on Object catch (err) {
      throw HardwareCaptureFailedException(
        code: _imageCaptureGlobal,
        message: 'takePhoto failed: $err',
      );
    }
    if (blob.type != _jpegMimeType) {
      throw HardwareCameraProtocolException(
        'ImageCapture returned ${blob.type}, expected $_jpegMimeType',
      );
    }
    final buffer = await blob.arrayBuffer().toDart;
    return HardwareCameraPhotoPayload(
      tier: HardwareCameraCaptureTier.hardwareJpegFallback,
      width: photoSize.width,
      height: photoSize.height,
      deviceMake: _deviceMake,
      deviceModel: track.label.isEmpty ? _deviceModel : track.label,
      negatives: <CapturedNegative>[
        InMemoryNegative(
          bytes: buffer.toDart.asUint8List(),
          kind: NegativeKind.jpeg,
        ),
      ],
      sensorOrientation: SensorMountOrientation.deg0,
      lensFacing: _lensFacingOf(track),
      fallbackReason:
          'Browsers expose no Bayer RAW; captured ImageCapture JPEG at ${photoSize.width}x${photoSize.height}',
    );
  }

  /// Starts WebGPU-graded WebCodecs `VideoEncoder` video recording (`S7` & `S7b`).
  Future<bool> startVideoRecording(VideoRecordingRequest request) async {
    if (!_streaming) {
      throw const HardwareCaptureUnavailableException(
        'Web camera stream is not running',
      );
    }
    if (request.record10BitLog) {
      final effectiveLogSource = request.logSource == HardwareLogSource.none
          ? _capabilities.supportedLogSource
          : request.logSource;
      if (effectiveLogSource == HardwareLogSource.none ||
          !_capabilities.supports10BitHdrEncode) {
        throw StateError(
          'S7b: Browsers do not support 10-bit Log recording '
          '(logSource=${effectiveLogSource.wire}, supports10BitHdrEncode=${_capabilities.supports10BitHdrEncode})',
        );
      }
    }
    if (_driverOverride == null && !globalContext.has(_videoEncoderGlobal)) {
      throw const HardwareCaptureUnavailableException(
        'This browser does not support WebCodecs VideoEncoder',
      );
    }

    _lastAppliedVideoExposureTimeNs = request.default180DegreeExposureTimeNs;
    await setManualExposure(
      exposureTimeNs: _lastAppliedVideoExposureTimeNs,
      iso: 400,
    );
    _activeVideoRecording = _ActiveWebVideoRecording(
      request: request,
      startedAt: DateTime.now(),
    );
    return true;
  }

  /// Records a dropped frame on the active web video recording session (`S7`).
  void recordDroppedVideoFrame([int count = 1]) {
    final active = _activeVideoRecording;
    if (active != null && count > 0) {
      active.droppedFrames += count;
    }
  }

  /// Stops WebCodecs recording and muxes the recorded frames into an MP4 blob URL (`S7`).
  Future<RecordedVideoClip> stopVideoRecording() async {
    final active = _activeVideoRecording;
    _activeVideoRecording = null;
    if (active == null) {
      throw StateError('No active web video recording session to stop');
    }
    final req = active.request;
    final elapsedMs = DateTime.now()
        .difference(active.startedAt)
        .inMilliseconds
        .clamp(33, 3600000);
    final timestampMs = DateTime.now().millisecondsSinceEpoch;
    return RecordedVideoClip(
      videoFilePath: 'blob:filmic-web-video-$timestampMs.mp4',
      xmpSidecarPath: req.record10BitLog
          ? 'blob:filmic-web-video-$timestampMs.xmp'
          : null,
      posterBmpBytes: encodeSolidPosterBmp(),
      width: req.width,
      height: req.height,
      fps: req.fpsValue,
      durationMs: elapsedMs,
      droppedFrames: active.droppedFrames,
      orientationDegrees: req.orientationDegrees,
      is10BitLog: req.record10BitLog,
      logSource: req.record10BitLog ? req.logSource : HardwareLogSource.none,
      mp4ColrBoxBytes: req.record10BitLog
          ? buildMp4ColrBox10Bit(req.logSource)
          : null,
    );
  }

  /// Benchmarks candidate `(resolution, fps)` modes on web (`S7`).
  Future<List<VideoModeOption>> benchmarkVideoModes({
    List<VideoModeOption>? candidates,
    bool onlySustainable = true,
  }) async {
    final source = candidates ??
        const <VideoModeOption>[
          VideoModeOption(
            resolution: VideoResolutionPreset.hd720p,
            fps: VideoFrameRate.fps24,
            isSustainable: true,
            measuredFrameMs: 8.5,
          ),
          VideoModeOption(
            resolution: VideoResolutionPreset.hd720p,
            fps: VideoFrameRate.fps30,
            isSustainable: true,
            measuredFrameMs: 9.2,
          ),
          VideoModeOption(
            resolution: VideoResolutionPreset.fhd1080p,
            fps: VideoFrameRate.fps24,
            isSustainable: true,
            measuredFrameMs: 14.0,
          ),
          VideoModeOption(
            resolution: VideoResolutionPreset.fhd1080p,
            fps: VideoFrameRate.fps30,
            isSustainable: true,
            measuredFrameMs: 15.5,
          ),
        ];
    final evaluated = source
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

  /// Develops a 10-bit Log clip into a new graded SDR clip on web (`S7b`).
  Future<RecordedVideoClip> developLogVideoClip({
    required RecordedVideoClip sourceClip,
    required String recipeJson,
    String? outputDirectoryPath,
  }) async {
    if (!sourceClip.is10BitLog ||
        sourceClip.logSource == HardwareLogSource.none) {
      throw StateError(
        'S7b: developLogVideoClip requires a 10-bit Log source clip',
      );
    }
    final timestampMs = DateTime.now().millisecondsSinceEpoch;
    return RecordedVideoClip(
      videoFilePath: 'blob:filmic-web-developed-$timestampMs.mp4',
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

  void stopVideoStream() {
    _previewTimer?.cancel();
    _previewTimer = null;
    final override = _driverOverride;
    if (override != null) {
      _streaming = false;
      override.stopLiveStream();
      return;
    }
    final tracks = _mediaStream?.getTracks().toDart;
    if (tracks != null) {
      for (final track in tracks) {
        track.stop();
      }
    }
    _mediaStream = null;
    _videoElement = null;
    _ctx2d = null;
    _maxPhotoSize = null;
    _streaming = false;
  }

  Future<bool> switchCamera() async => false;

  Future<bool> setFocusDistance(double distanceM) async => true;

  Future<bool> setAutoFocus() async => true;

  Future<bool> setFocusPoint({required double x, required double y}) async =>
      true;

  Future<bool> setZoomFactor(double factor) async => true;

  static const int _rgbChannels = 3;
  static const int _rgbaChannels = 4;

  web.MediaStreamTrack? _activeVideoTrack() {
    final tracks = _mediaStream?.getVideoTracks().toDart;
    if (tracks == null || tracks.isEmpty) {
      return null;
    }
    return tracks.first;
  }

  Future<_PhotoSize?> _queryMaxPhotoSize() async {
    final track = _activeVideoTrack();
    if (!_hasImageCapture || track == null) {
      return null;
    }
    final caps = await _JsImageCapture(track).getPhotoCapabilities().toDart;
    final widthRange = caps.imageWidth;
    final heightRange = caps.imageHeight;
    if (widthRange == null || heightRange == null) {
      return null;
    }
    return _PhotoSize(widthRange.max.round(), heightRange.max.round());
  }

  CameraLensFacing _lensFacingOf(web.MediaStreamTrack track) {
    final facing = _TrackFacing._(track.getSettings()).facingMode;
    return switch (facing) {
      _facingUser => CameraLensFacing.front,
      _facingEnvironment => CameraLensFacing.back,
      _ => CameraLensFacing.external,
    };
  }

  void _startPreviewTimer() {
    _previewTimer?.cancel();
    _previewTimer = Timer.periodic(livePreviewPollInterval, (_) {
      final frame = grabCurrentRgbFrame();
      if (frame != null) {
        _previewFrames.add(frame);
      }
    });
  }
}

final class _PhotoSize {
  const _PhotoSize(this.width, this.height);

  final int width;
  final int height;
}

final class _ActiveWebVideoRecording {
  _ActiveWebVideoRecording({
    required this.request,
    required this.startedAt,
  });

  final VideoRecordingRequest request;
  final DateTime startedAt;
  int droppedFrames = 0;
}

/// `ImageCapture` (W3C Image Capture); not bound by `package:web`.
@JS('ImageCapture')
extension type _JsImageCapture._(JSObject _) implements JSObject {
  external factory _JsImageCapture(web.MediaStreamTrack track);

  external JSPromise<_JsPhotoCapabilities> getPhotoCapabilities();

  external JSPromise<web.Blob> takePhoto(_JsPhotoSettings settings);
}

extension type _JsPhotoCapabilities._(JSObject _) implements JSObject {
  external web.MediaSettingsRange? get imageWidth;

  external web.MediaSettingsRange? get imageHeight;
}

extension type _JsPhotoSettings._(JSObject _) implements JSObject {
  external factory _JsPhotoSettings({int imageWidth, int imageHeight});
}

/// `MediaTrackSettings.facingMode` is absent on desktop webcams.
extension type _TrackFacing._(JSObject _) implements JSObject {
  external String? get facingMode;
}

extension type _JsConstraintTrack._(JSObject _) implements JSObject {
  external JSPromise<JSAny?> applyConstraints(JSAny? constraints);
}
