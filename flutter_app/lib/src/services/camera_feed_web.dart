import 'dart:async';
import 'dart:js_interop';
import 'dart:js_interop_unsafe';

import 'package:flutter/foundation.dart';
import 'package:web/web.dart' as web;

import '../core/constants/string_constants.dart';
import '../core/models/live_stream_size.dart';
import '../core/models/pro_studio_controls.dart';
import '../rust/api.dart' show computeLiveScopes;
import '../rust/api/framing_and_limits.dart';
import '../rust/frb_generated.dart';
import '../rust/scopes.dart' show AwbAlgorithm;
import 'camera_feed_web_interop.dart';
import 'hardware_camera_channel.dart' show CameraThermalPressure;
import 'hardware_camera_models.dart';
import 'video_recording_models.dart';
import 'web_camera/web_bounded_auto_exposure_tracker.dart';
import 'web_camera/web_camera_constraints_service.dart';
import 'web_camera/web_gpu_viewfinder.dart';
import 'web_camera/web_photo_capture_service.dart';
import 'web_camera/web_stream_constraints.dart';
import 'web_camera/web_video_media_service.dart';
import 'web_camera/web_video_recorder_service.dart';
import 'web_video_mime.dart';

export 'hardware_camera_channel.dart'
    show CameraThermalPressure, ThermalPressureFactor, ThermalPressureLevel;
export 'hardware_camera_errors.dart';
export 'hardware_camera_models.dart';
export 'host_camera_platform.dart' show HostCameraPlatform;
export 'video_recording_models.dart';
export 'web_camera/web_bounded_auto_exposure_tracker.dart';
export 'web_camera/web_camera_constraints_service.dart';
export 'web_camera/web_photo_capture_service.dart';
export 'web_camera/web_video_recorder_service.dart';

part 'web_camera/camera_feed_web_controls.dart';
part 'web_camera/camera_feed_web_recording_and_switch.dart';

/// Web operating-system descriptor paired with `dart:io` in `host_camera_platform.dart`.
abstract final class Platform {
  static const String operatingSystem = 'web';
}

/// Web implementation: `getUserMedia` into an offscreen `<video>` graded on [WebGpuViewfinder],
/// full-resolution ImageCapture stills, and `devicemotion` gravity.
class PlatformWebCameraController {
  PlatformWebCameraController({
    this._driverOverride,
    WebCameraConstraintsService? constraintsService,
    WebPhotoCaptureService? photoCaptureService,
    WebVideoRecorderService? videoRecorderService,
  }) : _constraintsService =
           constraintsService ?? const WebCameraConstraintsService(),
       _photoCaptureService = photoCaptureService ?? WebPhotoCaptureService(),
       _videoRecorderService =
           videoRecorderService ?? WebVideoRecorderService();

  static const String _canvasContext2d = '2d';
  static const String _deviceMake = 'WebRTC';
  static const String _cameraNotStartedReason =
      'Web browser camera not started yet';
  static const String _canvasContextUnavailableReason =
      'Canvas 2D context unavailable for the web preview';
  static const String _noImageCaptureFallbackReason =
      'This browser has no ImageCapture API; full-resolution stills are unavailable';
  static const String _imageCaptureJpegFallbackPrefix =
      'Browsers expose no Bayer RAW; stills are ImageCapture JPEGs at ';
  static const String _willReadFrequentlyKey = 'willReadFrequently';
  static const int _defaultIdealStreamWidth = 960;
  static const int _defaultIdealStreamHeight = 720;
  static const double defaultAspectRatio = 4.0 / 3.0;
  static const int _minSensorDimension = 1;
  static const int _maxSensorDimension = 65535;
  static const int _defaultSensorMinBound = 0;
  static const int _defaultVideoRecordingIso = 400;
  static const double _nanosecondsPerSecond = 1e9;
  static const double _lumaYPerIre = 2.55;
  static const int _defaultWebMeteredExposureNs = 16666667;
  static const int _defaultWebMeteredIso = 200;
  static const double _standardGravity = 9.80665;
  static const String _defaultWebCameraId = 'web_main';
  static const String _videoInputKind =
      WebCameraConstraintsService.videoInputKind;
  static const String _mediaDevicesProperty = 'mediaDevices';
  static const String _deviceMotionEventGlobal = 'DeviceMotionEvent';
  static const String _requestPermissionMethod = 'requestPermission';
  static const String _deviceMotionPermissionGranted = 'granted';
  static const LiveStreamState _stoppedWebgpuStreamState = LiveStreamState(
    started: false,
    previewRenderMode: PreviewRenderMode.htmlElementCanvas,
    htmlViewElementId: filmicWebgpuPreviewCanvasElementId,
  );

  static bool get _isBrowserMediaSupported =>
      web.window.isSecureContext &&
      web.window.navigator.has(_mediaDevicesProperty);

  final HardwareCameraDriver? _driverOverride;
  final WebCameraConstraintsService _constraintsService;
  final WebPhotoCaptureService _photoCaptureService;
  final WebVideoRecorderService _videoRecorderService;
  final WebVideoMediaService _videoMediaService = WebVideoMediaService();
  final WebGpuViewfinder _gpuViewfinder = WebGpuViewfinder();

  final StreamController<CapturedRgbCameraFrame> _previewFrames =
      StreamController<CapturedRgbCameraFrame>.broadcast();
  final StreamController<int?> _previewTextureIds =
      StreamController<int?>.broadcast(sync: true);
  final StreamController<HardwareShutterEvent> _hardwareShutterEvents =
      StreamController<HardwareShutterEvent>.broadcast(sync: true);
  final StreamController<CameraThermalPressure> _thermalPressureEvents =
      StreamController<CameraThermalPressure>.broadcast(sync: true);
  CameraThermalPressure _latestThermalPressure = CameraThermalPressure.nominal;

  web.HTMLVideoElement? _videoElement;
  web.HTMLCanvasElement? _canvasElement;
  web.CanvasRenderingContext2D? _ctx2d;
  web.HTMLCanvasElement? _qrScanCanvas;
  web.CanvasRenderingContext2D? _qrScanCtx;
  web.MediaStream? _mediaStream;
  web.MediaStream? _recordingCanvasStream;
  web.MediaStream? _recordingAudioStream;
  bool _deviceMotionPermissionRequested = false;
  WebPhotoSize? _maxPhotoSize;
  HardwareCameraCapabilities _capabilities =
      const HardwareCameraCapabilities.noHardware(
        reason: _cameraNotStartedReason,
      );
  LiveStreamState _liveStreamState = _stoppedWebgpuStreamState;
  int _width = 0;
  int _height = 0;
  bool _streaming = false;
  int _lastAppliedVideoExposureTimeNs = 0;
  final WebBoundedAutoExposureTracker _boundedAeTracker =
      WebBoundedAutoExposureTracker();
  bool _manualExposureActive = false;
  bool _aeAfExplicitlyLocked = false;
  bool _manualWhiteBalanceLocked = false;
  bool _halfPressTransientLock = false;
  (double, double)? _pinnedTapFocusPoint;
  Future<bool>? _activeStreamOpenFuture;
  Future<void>? _activeStillCaptureFuture;
  FlashMode _flashMode = FlashMode.off;
  AfAssistLightMode _afAssistLight = AfAssistLightMode.off;
  Timer? _afAssistPulseTimer;
  static const Duration _afAssistPulseDuration = Duration(milliseconds: 650);

  bool get isSupported => true;
  bool get isStreaming => _streaming;

  /// Live viewfinder stream size (`S1`); WebGPU grades the camera feed directly
  /// on the GPU, so request the crisp `960×720` / `720×960` HD tier.
  LiveStreamSize liveStreamSize({required bool isLandscape}) =>
      liveViewfinderStreamSize(
        highRes: true,
        isLandscape: isLandscape,
        zeroCopyTexture: false,
      );

  /// Browsers have no native Log/preview mode switching (`S7b`).
  Future<bool> configureVideoMode({
    required bool record10BitLog,
    required int width,
    required int height,
    required int fps,
    bool? inVideoMode,
    VideoStabilizationMode? videoStabilizationMode,
    int? exposureTimeNs,
    bool lock180ShutterAngle = false,
  }) => Future<bool>.value(false);
  bool get isRecordingVideo => _videoRecorderService.isRecording;
  int get lastAppliedVideoExposureTimeNs => _lastAppliedVideoExposureTimeNs;
  HardwareCameraCapabilities get capabilities => _capabilities;

  /// Live `focusDistance` telemetry in diopters (`1 / meters`) sampled from W3C `track.getSettings()`.
  double? get latestSensorFocusDistanceDiopters => _driverOverride != null
      ? _driverOverride.grabCurrentRgbFrame()?.sensorFocusDistanceDiopters
      : _constraintsService.readTrackFocusDistanceDiopters(_activeVideoTrack());
  AutoExposureLimits get autoExposureLimits => _boundedAeTracker.limits;
  bool get isBoundedExposureActive => _boundedAeTracker.isBoundedActive;
  bool get isAutoExposure => !_manualExposureActive;

  /// Active viewfinder texture / render-mode registration (`S1`).
  LiveStreamState get liveStreamState => _liveStreamState;

  /// Registered Flutter texture ID (`null` on web; web renders via [htmlViewElementId]).
  int? get previewTextureId => switch (_driverOverride) {
    final ZslTextureCameraDriver zsl => zsl.previewTextureId,
    _ => _liveStreamState.previewTextureId,
  };

  /// Active viewfinder rendering mode (`S1`).
  PreviewRenderMode get previewRenderMode => switch (_driverOverride) {
    final ZslTextureCameraDriver zsl => zsl.previewRenderMode,
    _ => _liveStreamState.previewRenderMode,
  };

  /// HTML element view ID (`'filmic-webgpu-preview-canvas'`) for WebGPU-graded `<canvas>` rendering (`S1`).
  String? get htmlViewElementId => filmicWebgpuPreviewCanvasElementId;

  /// Broadcast stream of active native preview texture IDs (`null` on web).
  Stream<int?> get previewTextureIds => _previewTextureIds.stream;

  /// Hardware shutter button events (injected in tests on web; keyboard handled by shell).
  Stream<HardwareShutterEvent> get hardwareShutterEvents =>
      _hardwareShutterEvents.stream;

  /// Injects a synthetic [HardwareShutterEvent] in widget/unit tests.
  void emitHardwareShutterEventForTesting(HardwareShutterEvent event) {
    if (!_hardwareShutterEvents.isClosed) {
      _hardwareShutterEvents.add(event);
    }
  }

  /// Thermal & camera pressure telemetry stream (web browsers have no native thermal channel).
  Stream<CameraThermalPressure> get thermalPressureStream =>
      _thermalPressureEvents.stream;

  /// Latest thermal & camera pressure snapshot.
  CameraThermalPressure get latestThermalPressure => _latestThermalPressure;

  /// Injects a synthetic [CameraThermalPressure] event in widget/unit tests.
  void emitThermalPressureForTesting(CameraThermalPressure pressure) {
    if (!_thermalPressureEvents.isClosed &&
        pressure != _latestThermalPressure) {
      _latestThermalPressure = pressure;
      _thermalPressureEvents.add(pressure);
    }
  }

  /// No-op on web where keyboard volume/shutter keys are handled by `FilmicStudioShell`.
  Future<bool> setHardwareShutterEnabled({required bool enabled}) =>
      Future<bool>.value(true);

  /// No-op on web where QR scanning is driven directly by rate-limited
  /// [captureQrScanRgbFrame] snapshots.
  Future<bool> setQrScannerEnabled({required bool enabled}) =>
      Future<bool>.value(true);

  /// Samples the active [web.HTMLVideoElement] at up to [maxLongEdge] (`<= 640 px`)
  /// using a reusable offscreen 2D canvas so dense Filmic Recipe QR codes decode
  /// cleanly even while WebGPU scope readback stays at `256 px`.
  QrScanRgbFrame? captureQrScanRgbFrame({int maxLongEdge = 640}) {
    final video = _videoElement;
    if (!_streaming || video == null || video.readyState < 2) {
      return null;
    }
    final vw = video.videoWidth;
    final vh = video.videoHeight;
    if (vw <= 0 || vh <= 0) {
      return null;
    }
    final clampedEdge = maxLongEdge.clamp(160, 640);
    final (targetW, targetH) = WebPhotoCaptureService.computeScaledDimensions(
      vw,
      vh,
      clampedEdge,
    );
    if (targetW < 16 || targetH < 16) {
      return null;
    }
    try {
      var canvas = _qrScanCanvas;
      var ctx = _qrScanCtx;
      if (canvas == null || ctx == null) {
        canvas = web.HTMLCanvasElement();
        ctx =
            canvas.getContext(
                  _canvasContext2d,
                  <String, Object?>{_willReadFrequentlyKey: true}.jsify(),
                )
                as web.CanvasRenderingContext2D?;
        if (ctx == null) {
          return null;
        }
        _qrScanCanvas = canvas;
        _qrScanCtx = ctx;
      }
      if (canvas.width != targetW || canvas.height != targetH) {
        canvas
          ..width = targetW
          ..height = targetH;
      }
      ctx.drawImage(video, 0, 0, targetW, targetH);
      final rgba = ctx.getImageData(0, 0, targetW, targetH).data.toDart;
      final pixelCount = targetW * targetH;
      if (rgba.length < pixelCount * 4) {
        return null;
      }
      final rgb = Uint8List(pixelCount * 3);
      var srcIdx = 0;
      var dstIdx = 0;
      for (var i = 0; i < pixelCount; i++) {
        rgb[dstIdx] = rgba[srcIdx];
        rgb[dstIdx + 1] = rgba[srcIdx + 1];
        rgb[dstIdx + 2] = rgba[srcIdx + 2];
        srcIdx += 4;
        dstIdx += 3;
      }
      return QrScanRgbFrame(rgbBytes: rgb, width: targetW, height: targetH);
    } on Object catch (err) {
      debugPrint(
        '[PlatformWebCameraController] captureQrScanRgbFrame skipped: $err',
      );
      return null;
    }
  }

  /// No-op on web, which has no hardware Camera Control overlay.
  Future<bool> syncCameraControls(CameraControlsConfig config) =>
      Future<bool>.value(true);

  /// Live preview frames from an injected driver (the browser camera renders
  /// through [gpuViewfinderReadbacks] instead).
  Stream<CapturedRgbCameraFrame> get previewFrames =>
      _driverOverride?.previewFrames() ?? _previewFrames.stream;

  /// Async scope / AWB / rangefinder readbacks from the WebGPU viewfinder; a GPU
  /// failure arrives as a [PreviewFramePollException] error event.
  Stream<GpuViewfinderReadback> get gpuViewfinderReadbacks =>
      _gpuViewfinder.readbacks;

  /// Pushes the grade inputs to the WebGPU viewfinder.
  void applyGpuViewfinderRecipe(GpuViewfinderRecipe recipe) =>
      _gpuViewfinder.applyRecipe(recipe);

  /// Pushes the mirror / split / crop transform to the WebGPU viewfinder.
  void applyGpuViewfinderView(GpuViewfinderView view) =>
      _gpuViewfinder.applyView(view);

  /// Requests iOS Safari 13+ `DeviceMotionEvent.requestPermission()` when required so
  /// `devicemotion` gravity / horizon-level events fire on mobile Safari.
  ///
  /// Only latches [_deviceMotionPermissionRequested] once granted (or on
  /// browsers without `requestPermission`); transient errors or non-granted
  /// results reset the latch so a subsequent user-gesture stream start can retry.
  Future<void> _requestDeviceMotionPermissionIfNeeded() async {
    if (_deviceMotionPermissionRequested) {
      return;
    }
    _deviceMotionPermissionRequested = true;
    try {
      final ctor = globalContext[_deviceMotionEventGlobal];
      if (ctor == null || ctor.isUndefinedOrNull || !ctor.isA<JSObject>()) {
        return;
      }
      final ctorObj = ctor as JSObject;
      if (!ctorObj.has(_requestPermissionMethod)) {
        return;
      }
      final promise = ctorObj.callMethod<JSPromise<JSString>>(
        _requestPermissionMethod.toJS,
      );
      final permission = (await promise.toDart).toDart;
      if (permission != _deviceMotionPermissionGranted) {
        _deviceMotionPermissionRequested = false;
      }
    } on Object catch (err, stackTrace) {
      _deviceMotionPermissionRequested = false;
      debugPrint(
        '[PlatformWebCameraController] DeviceMotionEvent.requestPermission note: $err\n$stackTrace',
      );
    }
  }

  /// Gravity from `devicemotion` `accelerationIncludingGravity`, converted to
  /// the [GravityVector] convention (g units, pointing toward the ground).
  Stream<GravityVector> get gravityVectors {
    final override = _driverOverride;
    if (override != null) return override.gravityVectors();
    return web.EventStreamProviders.deviceMotionEvent
        .forTarget(web.window)
        .map((event) => event.accelerationIncludingGravity)
        .where((a) => a != null && a.x != null && a.y != null && a.z != null)
        .map(
          (a) => GravityVector(
            x: -(a?.x ?? 0.0) / _standardGravity,
            y: -(a?.y ?? 0.0) / _standardGravity,
            z: -(a?.z ?? 0.0) / _standardGravity,
            source: GravitySource.accelerometer,
          ),
        );
  }

  /// Gravity + display rotation stream (web always resolves display rotation via browser layout).
  Stream<GravityOrientationSample> get orientationSamples => gravityVectors.map(
    (gravity) => GravityOrientationSample(gravity: gravity),
  );

  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async {
    final override = _driverOverride;
    if (override != null) {
      _capabilities = await override.probeCapabilities(lensFacing: lensFacing);
      return _capabilities;
    }
    if (!_isBrowserMediaSupported) {
      _capabilities = const HardwareCameraCapabilities.noHardware(
        reason: StringConstants.webCameraRequiresSecureContextReason,
      );
      return _capabilities;
    }
    final track = _activeVideoTrack();
    if (!_streaming || track == null) {
      _capabilities = const HardwareCameraCapabilities.noHardware(
        reason: _cameraNotStartedReason,
      );
      return _capabilities;
    }
    final photoSize = _maxPhotoSize;
    final settings = track.getSettings();
    final sensorWidth = (photoSize?.width ?? settings.width).clamp(
      _minSensorDimension,
      _maxSensorDimension,
    );
    final sensorHeight = (photoSize?.height ?? settings.height).clamp(
      _minSensorDimension,
      _maxSensorDimension,
    );
    final trackFacing = _constraintsService.lensFacingOf(track);
    final resolvedFacing = trackFacing == CameraLensFacing.external
        ? lensFacing
        : trackFacing;
    final trackCaps = _constraintsService.probeTrackExposureAndFocus(track);
    final cameraId = settings.deviceId.isEmpty
        ? _defaultWebCameraId
        : settings.deviceId;
    final enumeratedSpecs = await _constraintsService.enumeratePhysicalCameras(
      activeCameraId: cameraId,
      activeFacing: resolvedFacing,
      sensorWidth: sensorWidth,
      sensorHeight: sensorHeight,
      activeLabel: track.label,
    );
    _capabilities = HardwareCameraCapabilities(
      hasCameraHardware: true,
      supportsRawSensor: false,
      cameraId: cameraId,
      deviceMake: _deviceMake,
      deviceModel: track.label,
      cfaPattern: HardwareCameraCapabilities.noCfaPattern,
      sensorWidth: sensorWidth,
      sensorHeight: sensorHeight,
      lensFacing: resolvedFacing,
      sensorOrientation: SensorMountOrientation.deg0,
      rawResolutionMode: RawResolutionMode.none,
      physicalCameras: enumeratedSpecs,
      supportsFocusRegions: trackCaps.supportsFocusRegions,
      supportsExposureRegions: trackCaps.supportsExposureRegions,
      supportsAeLock: trackCaps.supportsAeLock,
      supportsAfLock: trackCaps.supportsAfLock,
      supportsManualFocus: trackCaps.supportsManualFocus,
      supportsFaceDetection: trackCaps.supportsFocusRegions,
      focusDistanceCalibration: trackCaps.supportsManualFocus
          ? FocusScaleCalibration.approximate
          : FocusScaleCalibration.uncalibrated,
      minFocusDistanceDiopters: trackCaps.minFocusDistanceDiopters,
      exposureCompensationRangeStops: trackCaps.exposureCompensationRangeStops,
      exposureTimeRangeNs: trackCaps.exposureTimeRangeNs,
      isoRange: trackCaps.isoRange,
      supportedLogSource: HardwareLogSource.none,
      supports10BitHdrEncode: false,
      supportsFlash:
          (photoSize?.supportedFillLightModes.contains('flash') ?? false) ||
          trackCaps.supportsTorch,
      supportsTorch: trackCaps.supportsTorch,
      fallbackReason: photoSize == null
          ? _noImageCaptureFallbackReason
          : '$_imageCaptureJpegFallbackPrefix${photoSize.width}x${photoSize.height}',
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
        previewRenderMode: PreviewRenderMode.engineFrameStream,
      );
      return _streaming;
    }
    return _openBrowserStream(
      WebCameraByFacing(lensFacing),
      targetWidth: targetWidth,
      targetHeight: targetHeight,
      lensFacing: lensFacing,
    );
  }

  Future<web.MediaStream> _acquireUserMediaStream(
    WebCameraSelector selector,
    int targetWidth,
    int targetHeight,
  ) async {
    final videoSpec = WebStreamConstraints.video(
      selector,
      targetWidth: targetWidth,
      targetHeight: targetHeight,
      fallbackAspectRatio: defaultAspectRatio,
    );
    final constraints = web.MediaStreamConstraints(
      video: videoSpec.jsify()!,
      audio: false.toJS,
    );
    try {
      return await web.window.navigator.mediaDevices
          .getUserMedia(constraints)
          .toDart;
    } on Object catch (strictErr, st) {
      if (!WebStreamConstraints.allowsRelaxedRetry(selector)) rethrow;
      debugPrint(
        '[PlatformWebCameraController] Strict constraints rejected ($strictErr\n$st); retrying relaxed',
      );
      return web.window.navigator.mediaDevices
          .getUserMedia(
            web.MediaStreamConstraints(video: true.toJS, audio: false.toJS),
          )
          .toDart;
    }
  }

  /// Stops any active stream and opens [selector] with a fresh `getUserMedia`.
  Future<bool> _openBrowserStream(
    WebCameraSelector selector, {
    required int targetWidth,
    required int targetHeight,
    required CameraLensFacing lensFacing,
  }) {
    final openFuture = _openBrowserStreamBody(
      selector,
      targetWidth: targetWidth,
      targetHeight: targetHeight,
      lensFacing: lensFacing,
    );
    _activeStreamOpenFuture = openFuture;
    return openFuture.whenComplete(() {
      if (identical(_activeStreamOpenFuture, openFuture)) {
        _activeStreamOpenFuture = null;
      }
    });
  }

  Future<bool> _openBrowserStreamBody(
    WebCameraSelector selector, {
    required int targetWidth,
    required int targetHeight,
    required CameraLensFacing lensFacing,
  }) async {
    if (_isBrowserMediaSupported) {
      // Request iOS Safari DeviceMotionEvent permission synchronously before
      // awaiting getUserMedia or video.play so a Retry/Start tap's user-gesture
      // token stays intact.
      unawaited(_requestDeviceMotionPermissionIfNeeded());
    }
    final inFlightStill = _activeStillCaptureFuture;
    if (inFlightStill != null) {
      await inFlightStill;
    }
    stopVideoStream();
    if (!_isBrowserMediaSupported) {
      _capabilities = const HardwareCameraCapabilities.noHardware(
        reason: StringConstants.webCameraRequiresSecureContextReason,
      );
      _liveStreamState = _stoppedWebgpuStreamState;
      return false;
    }
    web.MediaStream? stream;
    web.HTMLVideoElement? video;
    try {
      _gpuViewfinder.warmUp();
      stream = await _acquireUserMediaStream(
        selector,
        targetWidth,
        targetHeight,
      );
      video = web.HTMLVideoElement()
        ..autoplay = true
        ..muted = true
        ..playsInline = true
        ..srcObject = stream;
      await video.play().toDart;
      if (!_setupWebPreviewCanvas(stream, video)) return false;
      final activeTrack = _activeVideoTrack();
      if (activeTrack != null) {
        activeTrack.onended = ((web.Event _) {
          debugPrint(
            '[PlatformWebCameraController] Active MediaStream track ended',
          );
          stopVideoStream();
        }).toJS;
      }
      final attached = await _attachGpuViewfinder(video);
      if (!attached) {
        return false;
      }
      _maxPhotoSize = await _photoCaptureService.queryMaxPhotoSize(activeTrack);
      await probeCapabilities(lensFacing: lensFacing);
      _boundedAeTracker.resetTrackState();
      if (_boundedAeTracker.limits.isActive && !_manualExposureActive) {
        await _applyWebAutoExposureLimits(activeTrack);
      }
      if (_flashMode == FlashMode.torch && _capabilities.supportsTorch) {
        await _constraintsService.setTorch(activeTrack, enabled: true);
      }
      return true;
    } on Object catch (err, st) {
      if (stream != null) _cleanupFailedStream(stream, video);
      debugPrint(
        '[PlatformWebCameraController] _openBrowserStream failed: $err\n$st',
      );
      _handleWebCameraError(err);
      return false;
    }
  }

  bool _setupWebPreviewCanvas(
    web.MediaStream stream,
    web.HTMLVideoElement video,
  ) {
    final (vw, vh) = (video.videoWidth, video.videoHeight);
    final hasDims = vw > 0 && vh > 0;
    final (
      int frameWidth,
      int frameHeight,
    ) = WebPhotoCaptureService.computeScaledDimensions(
      hasDims ? vw : _defaultIdealStreamWidth,
      hasDims ? vh : _defaultIdealStreamHeight,
      WebPhotoCaptureService.maxPreviewDimension,
    );
    final canvas = web.HTMLCanvasElement()
      ..width = frameWidth
      ..height = frameHeight;
    final ctx =
        canvas.getContext(
              _canvasContext2d,
              <String, Object?>{_willReadFrequentlyKey: true}.jsify(),
            )
            as web.CanvasRenderingContext2D?;
    if (ctx == null) {
      _cleanupFailedStream(stream, video);
      _capabilities = const HardwareCameraCapabilities.noHardware(
        reason: _canvasContextUnavailableReason,
      );
      return false;
    }
    _mediaStream = stream;
    _videoElement = video;
    _canvasElement = canvas;
    _ctx2d = ctx;
    _width = frameWidth;
    _height = frameHeight;
    _streaming = true;
    _liveStreamState = const LiveStreamState(
      started: true,
      previewRenderMode: PreviewRenderMode.htmlElementCanvas,
      htmlViewElementId: filmicWebgpuPreviewCanvasElementId,
    );
    return true;
  }

  /// `false` when WebGPU is missing (loud, no CPU fallback) or a newer start /
  /// stop superseded this stream while the device was opening.
  Future<bool> _attachGpuViewfinder(web.HTMLVideoElement video) async {
    try {
      return await _gpuViewfinder.attach(video);
    } on Object catch (err, st) {
      debugPrint(
        '[PlatformWebCameraController] WebGPU viewfinder failed: $err\n$st',
      );
      if (identical(_videoElement, video)) {
        stopVideoStream();
        _capabilities = const HardwareCameraCapabilities.noHardware(
          reason: StringConstants.webGpuViewfinderUnavailableReason,
        );
      }
      return false;
    }
  }

  void _handleWebCameraError(Object err) {
    final typedError = mapJsMediaError(err);
    _capabilities = HardwareCameraCapabilities.noHardware(
      reason: typedError.message,
    );
    _liveStreamState = _stoppedWebgpuStreamState;
    _streaming = false;
  }

  void _stopActiveStreams(web.MediaStream? stream) {
    if (stream == null) return;
    for (final track in stream.getTracks().toDart) {
      try {
        track.onended = null;
        track.stop();
      } on Object catch (err, st) {
        debugPrint(
          '[PlatformWebCameraController] Track shutdown error: $err\n$st',
        );
      }
    }
  }

  static void _teardownVideoElement(web.HTMLVideoElement? video) {
    if (video == null) return;
    try {
      video.pause();
      video.srcObject = null;
      video.remove();
    } on Object catch (err, st) {
      debugPrint(
        '[PlatformWebCameraController] Video teardown error: $err\n$st',
      );
    }
  }

  void _cleanupFailedStream(
    web.MediaStream stream,
    web.HTMLVideoElement? video,
  ) {
    _stopActiveStreams(stream);
    _teardownVideoElement(video);
  }

  int get _effectiveStreamWidth =>
      _width > 0 ? _width : _defaultIdealStreamWidth;

  int get _effectiveStreamHeight =>
      _height > 0 ? _height : _defaultIdealStreamHeight;

  /// Disposes active web camera controllers and streams.
  void dispose() {
    stopVideoStream();
    _gpuViewfinder.dispose();
    _videoRecorderService.dispose();
    if (!_previewFrames.isClosed) unawaited(_previewFrames.close());
    if (!_previewTextureIds.isClosed) unawaited(_previewTextureIds.close());
    if (!_hardwareShutterEvents.isClosed) {
      unawaited(_hardwareShutterEvents.close());
    }
    if (!_thermalPressureEvents.isClosed) {
      unawaited(_thermalPressureEvents.close());
    }
  }
}
