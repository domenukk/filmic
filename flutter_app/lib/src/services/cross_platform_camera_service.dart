import 'package:flutter/foundation.dart';

import '../core/models/live_stream_size.dart';
import '../core/models/pro_studio_controls.dart';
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
  CrossPlatformCameraService({
    HardwareCameraDriver? driverOverride,
    PlatformWebCameraController? controllerOverride,
  }) : _controller = controllerOverride ??
            PlatformWebCameraController(driverOverride: driverOverride);

  final PlatformWebCameraController _controller;

  bool get isWebCameraSupported => _controller.isSupported;
  bool get isLiveCameraStreaming => _controller.isStreaming;
  HardwareCameraCapabilities get capabilities => _controller.capabilities;

  /// Live viewfinder stream size for this host and display orientation (`S1`).
  LiveStreamSize liveStreamSize({required bool isLandscape}) =>
      _controller.liveStreamSize(isLandscape: isLandscape);

  /// Syncs the native camera session with Log mode and live video preview
  /// controls (`S7b`); see [PlatformWebCameraController.configureVideoMode].
  Future<bool> configureVideoMode({
    required bool record10BitLog,
    required int width,
    required int height,
    required int fps,
    bool? inVideoMode,
    VideoStabilizationMode? videoStabilizationMode,
    int? exposureTimeNs,
    bool lock180ShutterAngle = false,
  }) =>
      _controller.configureVideoMode(
        record10BitLog: record10BitLog,
        width: width,
        height: height,
        fps: fps,
        inVideoMode: inVideoMode,
        videoStabilizationMode: videoStabilizationMode,
        exposureTimeNs: exposureTimeNs,
        lock180ShutterAngle: lock180ShutterAngle,
      );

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

  /// Hardware shutter button and Camera Control events from native Android/iOS plugins.
  Stream<HardwareShutterEvent> get hardwareShutterEvents =>
      _controller.hardwareShutterEvents;

  /// Deduplicated device thermal & camera system pressure telemetry stream.
  Stream<CameraThermalPressure> get thermalPressureStream =>
      _controller.thermalPressureStream;

  /// Most recent native thermal & camera system pressure snapshot.
  CameraThermalPressure get latestThermalPressure =>
      _controller.latestThermalPressure;

  /// Injects a synthetic [CameraThermalPressure] event in widget/unit tests.
  @visibleForTesting
  void emitThermalPressureForTesting(CameraThermalPressure pressure) =>
      _controller.emitThermalPressureForTesting(pressure);

  /// Injects a synthetic [HardwareShutterEvent] in widget/unit tests.
  @visibleForTesting
  void emitHardwareShutterEventForTesting(HardwareShutterEvent event) =>
      _controller.emitHardwareShutterEventForTesting(event);

  /// Enables or disables native hardware volume-key / Camera Control shutter interception.
  Future<bool> setHardwareShutterEnabled({required bool enabled}) =>
      _controller.setHardwareShutterEnabled(enabled: enabled);

  /// Enables or disables Android's full-resolution off-thread Camera2 `Y`-plane QR scanner.
  Future<bool> setQrScannerEnabled({required bool enabled}) =>
      _controller.setQrScannerEnabled(enabled: enabled);

  /// Captures a `<= 640 px` `HTMLVideoElement` RGB8 snapshot on Web for live QR scanning
  /// (`null` on IO platforms where native Y-plane or full-res preview frames are scanned).
  QrScanRgbFrame? captureQrScanRgbFrame({int maxLongEdge = 640}) =>
      _controller.captureQrScanRgbFrame(maxLongEdge: maxLongEdge);

  /// Mirrors the Camera Control overlay layout and values to the native plugin.
  Future<bool> syncCameraControls(CameraControlsConfig config) =>
      _controller.syncCameraControls(config);

  /// Live preview frames (broadcast); poll failures arrive as
  /// [PreviewFramePollException] error events.
  Stream<CapturedRgbCameraFrame> get previewFrames => _controller.previewFrames;

  /// Async scope / AWB / rangefinder readbacks of the web WebGPU viewfinder
  /// ([PreviewRenderMode.htmlElementCanvas]); GPU failures arrive as
  /// [PreviewFramePollException] error events.
  Stream<GpuViewfinderReadback> get gpuViewfinderReadbacks =>
      _controller.gpuViewfinderReadbacks;

  /// Pushes grade inputs to the web WebGPU viewfinder.
  void applyGpuViewfinderRecipe(GpuViewfinderRecipe recipe) =>
      _controller.applyGpuViewfinderRecipe(recipe);

  /// Pushes the mirror / split / crop transform to the web WebGPU viewfinder.
  void applyGpuViewfinderView(GpuViewfinderView view) =>
      _controller.applyGpuViewfinderView(view);

  /// Device gravity for orientation + horizon level; sensor failures arrive as
  /// [GravitySensorException] error events.
  Stream<GravityVector> get gravityVectors => _controller.gravityVectors;

  /// Alias for [gravityVectors].
  Stream<GravityVector> get gravityEvents => gravityVectors;

  /// Combined gravity + OS display rotation stream (`0`/`90`/`180`/`270` CCW).
  ///
  /// Subclasses overriding [gravityEvents] or [gravityVectors] without
  /// overriding [orientationSamples] automatically preserve their custom
  /// gravity stream.
  Stream<GravityOrientationSample> get orientationSamples =>
      runtimeType == CrossPlatformCameraService
          ? _controller.orientationSamples
          : gravityEvents.map(
              (gravity) => GravityOrientationSample(gravity: gravity),
            );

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

  /// Switches camera lens facing (`front` <-> `back`) when a secondary camera is available.
  Future<bool> switchCamera() => _controller.switchCamera();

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
      _controller.setFocusMeteringPoint(
        normX: normX,
        normY: normY,
        sensorLeft: sensorLeft,
        sensorTop: sensorTop,
        sensorRight: sensorRight,
        sensorBottom: sensorBottom,
        continuousTracking: continuousTracking,
      );

  /// Sets auto-exposure compensation bias in EV stops (`S5`).
  Future<bool> setExposureBias(double evStops) =>
      _controller.setExposureBias(evStops);

  /// Locks or unlocks auto-exposure and autofocus (`S5`).
  Future<bool> setAeAfLock({required bool locked}) =>
      _controller.setAeAfLock(locked: locked);

  /// Locks or unlocks hardware ISP auto white balance (`AWB`) without disturbing AE/AF.
  Future<bool> setWhiteBalanceLock({required bool locked}) =>
      _controller.setWhiteBalanceLock(locked: locked);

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

  /// Configures hardware flash / continuous LED torch and the optional 20% AF-assist helping light.
  Future<bool> setFlashConfiguration({
    required FlashMode flashMode,
    required AfAssistLightMode afAssistLight,
  }) =>
      _controller.setFlashConfiguration(
        flashMode: flashMode,
        afAssistLight: afAssistLight,
      );

  /// Switches to manual exposure and sets sensor exposure time (ns) and ISO sensitivity (`S5`).
  Future<bool> setManualExposure({
    required int exposureTimeNs,
    required int iso,
  }) =>
      _controller.setManualExposure(
        exposureTimeNs: exposureTimeNs,
        iso: iso,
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
      _controller.setAutoExposureLimits(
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

  /// Half-presses the shutter (finger down / hardware key): triggers AF and locks focus (`S6`).
  Future<bool> prepareShutterHalfPress() =>
      _controller.prepareShutterHalfPress();

  /// Cancels an aborted shutter half-press AF/AE lock without capturing (`S6`, `AF-15`).
  Future<bool> cancelShutterHalfPress() => _controller.cancelShutterHalfPress();

  /// Latest live sensor focus distance in diopters (`1 / meters`), when reported by the active camera or Web track.
  double? get latestSensorFocusDistanceDiopters =>
      _controller.latestSensorFocusDistanceDiopters;

  /// Releases the shutter from the ZSL RAW ring buffer (`S6`), recording `exposureLatencyMs`.
  Future<CapturedPhotoBatch?> releaseShutterFromZslRing(
    HardwareCaptureRequest request,
  ) =>
      _controller.releaseShutterFromZslRing(request);

  CapturedRgbCameraFrame? pollLiveCameraRgbFrame() =>
      _controller.grabCurrentRgbFrame();

  /// Forwards a live ungraded RGB preview frame (desktop V4L2 or WebGPU readback)
  /// to the platform camera controller for stream listeners and bounded-AE luma recovery.
  void notifyDesktopFrameAvailable(CapturedRgbCameraFrame frame) =>
      _controller.notifyDesktopFrameAvailable(frame);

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

  /// Clears any stale active video recording state without finalizing a clip.
  void cancelActiveVideoRecording() =>
      _controller.cancelActiveVideoRecording();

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
    String? stockId,
  }) =>
      _controller.developLogVideoClip(
        sourceClip: sourceClip,
        recipeJson: recipeJson,
        outputDirectoryPath: outputDirectoryPath,
        stockId: stockId,
      );

  /// Whether recorded negatives can be developed into graded clips on this platform.
  bool get supportsVideoDevelop => _controller.supportsVideoDevelop;

  /// Whether the camera can switch lenses/facing while a recording continues.
  bool get supportsCameraSwitchWhileRecording =>
      _controller.supportsCameraSwitchWhileRecording;

  /// Whether the camera can take a still photo while a recording runs.
  bool get supportsStillCaptureWhileRecording =>
      _controller.supportsStillCaptureWhileRecording;

  /// Whether the active/most recent recording fell back to silent video
  /// because microphone permission was denied.
  bool get lastRecordingAudioPermissionDenied =>
      _controller.lastRecordingAudioPermissionDenied;

  /// Live recording paths and geometry returned by the most recent
  /// [startVideoRecording] call, or `null` when unavailable.
  StartedVideoRecordingInfo? get lastStartedVideoRecording =>
      _controller.lastStartedVideoRecording;

  /// Inspects a recorded or interrupted fragmented video clip on disk via the
  /// native platform plugin, returning `null` when inspection is unavailable.
  Future<RecoveredVideoClipInspection?> inspectVideoClip(String path) =>
      _controller.inspectVideoClip(path);

  /// Develops the negative at [sourcePath] into a graded clip at [outputPath] through the
  /// Rust film-stock pipeline, in the background. Poll [videoDevelopProgress] meanwhile.
  Future<DevelopedVideoClip> developVideoClip({
    required String jobId,
    required String sourcePath,
    required String outputPath,
    required String recipeJson,
    required String stockName,
    required HardwareLogSource logSource,
  }) =>
      _controller.developVideoClip(
        jobId: jobId,
        sourcePath: sourcePath,
        outputPath: outputPath,
        recipeJson: recipeJson,
        stockName: stockName,
        logSource: logSource,
      );

  /// Fraction of job [jobId] developed so far, or `null` when it is not running.
  Future<double?> videoDevelopProgress(String jobId) =>
      _controller.videoDevelopProgress(jobId);

  /// Extracts evenly spaced downscaled BMP scrub frames from [videoPath].
  Future<List<Uint8List>> extractVideoScrubFrames({
    required String videoPath,
    int frameCount = 16,
    int maxEdge = 480,
  }) =>
      _controller.extractVideoScrubFrames(
        videoPath: videoPath,
        frameCount: frameCount,
        maxEdge: maxEdge,
      );

  /// Decodes a single preview frame near [timeMs] from [videoPath].
  Future<Uint8List?> extractVideoFrameAtMs({
    required String videoPath,
    required int timeMs,
    int maxEdge = 1080,
    bool exactFrame = true,
  }) =>
      _controller.extractVideoFrameAtMs(
        videoPath: videoPath,
        timeMs: timeMs,
        maxEdge: maxEdge,
        exactFrame: exactFrame,
      );

  /// Returns whether [path] is already a completed, non-empty video file on disk.
  Future<bool> hasCompletedVideoFile(String path) =>
      _controller.hasCompletedVideoFile(path);

  /// Deletes a superseded developed clip file.
  Future<void> deleteVideoFile(String path) =>
      _controller.deleteVideoFile(path);

  /// Moves a clip file into [directory]; see
  /// [PlatformWebCameraController.relocateVideoFile].
  Future<String?> relocateVideoFile(String path, String directory) =>
      _controller.relocateVideoFile(path, directory);

  /// Non-destructively copies an external video clip into [directory] under [targetFileName].
  Future<String?> copyVideoFileToDirectory(
    String sourcePath,
    String directory, {
    required String targetFileName,
  }) =>
      _controller.copyVideoFileToDirectory(
        sourcePath,
        directory,
        targetFileName: targetFileName,
      );

  /// Writes external video [bytes] into [directory] (or creates a browser `blob:` URL on Web).
  Future<String?> writeVideoBytesToDirectory(
    Uint8List bytes,
    String directory, {
    required String targetFileName,
  }) =>
      _controller.writeVideoBytesToDirectory(
        bytes,
        directory,
        targetFileName: targetFileName,
      );

  /// Stops development job [jobId].
  Future<void> cancelVideoDevelop(String jobId) =>
      _controller.cancelVideoDevelop(jobId);

  void disableLiveCamera() => _controller.stopVideoStream();

  /// Releases underlying camera resources, texture controllers, and stream sinks.
  void dispose() => _controller.dispose();
}
