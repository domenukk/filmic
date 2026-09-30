import 'camera_feed_io.dart'
    if (dart.library.js_interop) 'camera_feed_web.dart';

export '../core/models/camera_state.dart' show NativePhotoCapture;
export 'camera_feed_io.dart'
    if (dart.library.js_interop) 'camera_feed_web.dart';

/// Unified cross-platform camera acquisition service.
///
/// Prioritizes each device's native 16-bit `RAW_SENSOR` / DNG stack (`DngCreator` on Android Camera2,
/// AVFoundation RAW / ProRAW on iOS) and uses the hardware JPEG tier when a phone, auxiliary lens,
/// desktop V4L2 camera, or browser does not deliver RAW. Negatives are written to the app capture
/// cache by the native side and arrive as [CapturedNegative]s; failures are typed
/// [HardwareCameraException]s.
class CrossPlatformCameraService {
  CrossPlatformCameraService({HardwareCameraDriver? driverOverride})
      : _controller =
            PlatformWebCameraController(driverOverride: driverOverride);

  final PlatformWebCameraController _controller;

  bool get isWebCameraSupported => _controller.isSupported;
  bool get isLiveCameraStreaming => _controller.isStreaming;
  HardwareCameraCapabilities get capabilities => _controller.capabilities;

  /// Active viewfinder texture / render-mode registration (`S1`).
  LiveStreamState get liveStreamState => _controller.liveStreamState;

  /// Registered Flutter texture ID (`SurfaceProducer` / `FlutterTexture`), if active (`S1`).
  int? get previewTextureId => _controller.previewTextureId;

  /// Active viewfinder rendering mode (`S1`).
  PreviewRenderMode get previewRenderMode => _controller.previewRenderMode;

  /// HTML element view ID (`'filmic-webgpu-preview-canvas'` on web, `null` on I/O) (`S1`).
  String? get htmlViewElementId => _controller.htmlViewElementId;

  /// Broadcast stream of active native preview texture IDs (`S1`).
  Stream<int?> get previewTextureIds => _controller.previewTextureIds;

  /// Live preview frames (broadcast); poll failures arrive as
  /// [PreviewFramePollException] error events.
  Stream<CapturedRgbCameraFrame> get previewFrames => _controller.previewFrames;

  /// Device gravity for orientation + horizon level; sensor failures arrive as
  /// [GravitySensorException] error events.
  Stream<GravityVector> get gravityVectors => _controller.gravityVectors;

  /// Alias for [gravityVectors].
  Stream<GravityVector> get gravityEvents => _controller.gravityVectors;

  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) =>
      _controller.probeCapabilities(lensFacing: lensFacing);

  Future<bool> enableLiveCamera({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) =>
      _controller.startVideoStream(
        targetWidth: width,
        targetHeight: height,
        lensFacing: lensFacing,
      );

  /// Starts the live viewfinder stream and returns its [LiveStreamState] (`S1`).
  Future<LiveStreamState> startLiveStream({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) =>
      _controller.startLiveStream(
        targetWidth: width,
        targetHeight: height,
        lensFacing: lensFacing,
      );

  /// Selects a physical camera lens by `cameraId` (`S3`).
  Future<bool> selectPhysicalCamera(String cameraId) =>
      _controller.selectPhysicalCamera(cameraId);

  /// Sets the focus and metering region on the active camera sensor (`S5`).
  Future<bool> setFocusMeteringPoint({
    required double normX,
    required double normY,
    required int sensorLeft,
    required int sensorTop,
    required int sensorRight,
    required int sensorBottom,
  }) =>
      _controller.setFocusMeteringPoint(
        normX: normX,
        normY: normY,
        sensorLeft: sensorLeft,
        sensorTop: sensorTop,
        sensorRight: sensorRight,
        sensorBottom: sensorBottom,
      );

  /// Sets auto-exposure compensation bias in EV stops (`S5`).
  Future<bool> setExposureBias(double evStops) =>
      _controller.setExposureBias(evStops);

  /// Locks or unlocks auto-exposure and autofocus (`S5`).
  Future<bool> setAeAfLock({required bool locked}) =>
      _controller.setAeAfLock(locked: locked);

  /// Switches to manual focus and sets focus distance in diopters or normalized lens position (`S5`).
  Future<bool> setManualFocus({required double focusDioptersOrNorm}) =>
      _controller.setManualFocus(focusDioptersOrNorm: focusDioptersOrNorm);

  /// Sets manual focus distance in meters directly.
  Future<bool> setFocusDistance(double distanceM) =>
      _controller.setFocusDistance(distanceM);

  /// Restores continuous autofocus.
  Future<bool> setAutoFocus() => _controller.setAutoFocus();

  /// Sets point-of-interest focus and exposure coordinates.
  Future<bool> setFocusPoint({required double x, required double y}) =>
      _controller.setFocusPoint(x: x, y: y);

  /// Sets optical or digital zoom factor.
  Future<bool> setZoomFactor(double factor) =>
      _controller.setZoomFactor(factor);

  /// Switches to manual exposure and sets sensor exposure time (ns) and ISO sensitivity (`S5`).
  Future<bool> setManualExposure({
    required int exposureTimeNs,
    required int iso,
  }) =>
      _controller.setManualExposure(
        exposureTimeNs: exposureTimeNs,
        iso: iso,
      );

  /// Half-presses the shutter (finger down / hardware key): triggers AF and locks focus (`S6`).
  Future<bool> prepareShutterHalfPress() =>
      _controller.prepareShutterHalfPress();

  /// Releases the shutter from the ZSL RAW ring buffer (`S6`), recording `exposureLatencyMs`.
  Future<CapturedPhotoBatch?> releaseShutterFromZslRing(
    HardwareCaptureRequest request,
  ) =>
      _controller.releaseShutterFromZslRing(request);

  CapturedRgbCameraFrame? pollLiveCameraRgbFrame() =>
      _controller.grabCurrentRgbFrame();

  /// Captures a full-resolution negative; `null` means this platform has no
  /// camera stack. Native failures throw [HardwareCameraException].
  Future<HardwareCameraPhotoPayload?> captureStillPhoto(
    HardwareCaptureRequest request,
  ) =>
      _controller.captureStillPhoto(request);

  /// True while an `S7` / `S7b` video recording session is active.
  bool get isRecordingVideo => _controller.isRecordingVideo;

  /// Last sensor exposure duration (ns) applied by the 180-degree shutter rule (`S7`).
  int get lastAppliedVideoExposureTimeNs =>
      _controller.lastAppliedVideoExposureTimeNs;

  /// Starts recording graded SDR or 10-bit Log video (`S7` & `S7b`).
  Future<bool> startVideoRecording(VideoRecordingRequest request) =>
      _controller.startVideoRecording(request);

  /// Records dropped video frame(s) on the active recording session (`S7`).
  void recordDroppedVideoFrame([int count = 1]) =>
      _controller.recordDroppedVideoFrame(count);

  /// Stops the active video recording and returns the finalized [RecordedVideoClip] (`S7` & `S7b`).
  Future<RecordedVideoClip> stopVideoRecording() =>
      _controller.stopVideoRecording();

  /// Benchmarks candidate `(resolution, fps)` modes on-device and filters to sustainable modes (`S7`).
  Future<List<VideoModeOption>> benchmarkVideoModes({
    List<VideoModeOption>? candidates,
    bool onlySustainable = true,
  }) =>
      _controller.benchmarkVideoModes(
        candidates: candidates,
        onlySustainable: onlySustainable,
      );

  /// Develops a recorded 10-bit Log clip into a new graded SDR video file while leaving the
  /// original Log clip untouched on disk (`S7b`).
  Future<RecordedVideoClip> developLogVideoClip({
    required RecordedVideoClip sourceClip,
    required String recipeJson,
    String? outputDirectoryPath,
  }) =>
      _controller.developLogVideoClip(
        sourceClip: sourceClip,
        recipeJson: recipeJson,
        outputDirectoryPath: outputDirectoryPath,
      );

  void disableLiveCamera() => _controller.stopVideoStream();
}
