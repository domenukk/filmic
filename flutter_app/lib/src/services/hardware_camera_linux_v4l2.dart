import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:path_provider/path_provider.dart';

import 'hardware_camera_channel.dart';
import 'hardware_camera_linux_v4l2_bounds.dart';
import 'hardware_camera_linux_v4l2_parser.dart';
import 'hardware_camera_models.dart';
import 'io_camera/desktop_ffmpeg_preview_stream.dart';

export 'hardware_camera_linux_v4l2_bounds.dart';
export 'hardware_camera_linux_v4l2_parser.dart';

part 'hardware_camera_linux_v4l2_controls.dart';

/// External process execution hook for `v4l2-ctl` and `ffmpeg`, injectable in unit tests.
typedef V4l2ProcessRunner = Future<ProcessResult> Function(
  String executable,
  List<String> arguments, {
  required Duration timeout,
});

/// Linux V4L2 camera access through `v4l2-ctl` (sizes/controls) and `ffmpeg` (capture).
final class LinuxV4l2Camera {
  const LinuxV4l2Camera(
    this.devicePath, {
    @visibleForTesting V4l2ProcessRunner? processRunner,
  }) : _processRunner = processRunner;

  final String devicePath;
  final V4l2ProcessRunner? _processRunner;

  static final Map<String, V4l2AutoExposureBounds> _activeBoundsByDevice =
      <String, V4l2AutoExposureBounds>{};
  static final Set<String> _clampedDevices = <String>{};
  static final Map<String, (double, double)> _pinnedTapPointsByDevice =
      <String, (double, double)>{};
  static final Set<String> _explicitAeAfLockedDevices = <String>{};
  static final Set<String> _manualFocusDevices = <String>{};
  static final Set<String> _manualExposureDevices = <String>{};
  static final Set<String> _halfPressLockedDevices = <String>{};
  static final Map<String, Future<void>> _activePreviewByDevice =
      <String, Future<void>>{};
  static final Map<String, Future<void>> _activeStillCaptureByDevice =
      <String, Future<void>>{};
  static final Map<String, DesktopFfmpegPreviewStream> _previewStreamByDevice =
      <String, DesktopFfmpegPreviewStream>{};
  static final Map<String, V4l2ControlInventory> _probedControlsByDevice =
      <String, V4l2ControlInventory>{};

  /// Clears per-device guardrail state between isolated unit tests.
  @visibleForTesting
  static void resetGuardrailsForTesting() {
    for (final stream in _previewStreamByDevice.values) {
      unawaited(stream.stop());
    }
    _previewStreamByDevice.clear();
    _probedControlsByDevice.clear();
    _activeBoundsByDevice.clear();
    _clampedDevices.clear();
    _pinnedTapPointsByDevice.clear();
    _explicitAeAfLockedDevices.clear();
    _manualFocusDevices.clear();
    _manualExposureDevices.clear();
    _halfPressLockedDevices.clear();
    _activePreviewByDevice.clear();
    _activeStillCaptureByDevice.clear();
  }

  /// Stops any persistent `ffmpeg` preview stream holding [devicePath].
  Future<void> stopPreviewStream() async {
    final active = _previewStreamByDevice.remove(devicePath);
    if (active != null) {
      await active.stop();
    }
    final inFlight = _activePreviewByDevice[devicePath];
    if (inFlight != null) {
      await inFlight;
    }
  }

  /// Whether [devicePath] currently has a half-press AE/AF lock active.
  @visibleForTesting
  bool get isHalfPressLockedForTesting =>
      _halfPressLockedDevices.contains(devicePath);

  /// Whether [devicePath] is currently executing a still photo capture.
  @visibleForTesting
  bool get isStillCaptureInFlightForTesting =>
      _activeStillCaptureByDevice.containsKey(devicePath);

  /// Active auto-exposure guardrail bounds stored for [devicePath].
  V4l2AutoExposureBounds get activeAutoExposureBounds =>
      _activeBoundsByDevice[devicePath] ?? V4l2AutoExposureBounds.unrestricted;

  static const String _devicePrefix = '/dev/video';
  static const int _maxScanDevices = 64;
  static const String _v4l2Ctl = 'v4l2-ctl';
  static const String _ffmpeg = 'ffmpeg';
  static const String _captureSubdir = 'captures';
  static const String _captureFilePrefix = 'filmic_v4l2_';
  static const String _deviceMake = 'Linux V4L2';

  /// Process timeouts for external CLI calls.
  static const Duration _v4l2ProcessTimeout = Duration(seconds: 5);
  static const Duration _ffmpegProcessTimeout = Duration(seconds: 10);

  /// Process exit codes, error codes, and shared scale constants.
  static const int _exitCodeSuccess = 0;
  static const String _cacheDirErrorCode = 'CACHE_DIR_ERROR';
  static const double _v4l2EvStopMultiplier = 1000.0;
  static const double _v4l2MaxDiopters = 10.0;
  static const double _defaultWebcamFocalMm = 3.6;
  static const double _defaultWebcamSensorWidthMm = 4.8;
  static const double _defaultWebcamSensorHeightMm = 3.6;
  static const double _defaultWebcamEquivalentFocalMm = 28.0;
  static const int _nanosPerHundredMicros = 100000;

  static const String _flutterTestEnvKey = 'FLUTTER_TEST';
  static const String _rawVideoFormat = 'rawvideo';
  static const String _rgb24PixFmt = 'rgb24';
  static const String _videoFilterFlag = '-vf';
  static const String _pixFmtFlag = '-pix_fmt';
  static const String _stdoutPipeTarget = 'pipe:1';
  static const int _rgbBytesPerPixel = 3;
  static const int _defaultPreviewFallbackWidth = 360;
  static const int _defaultPreviewFallbackHeight = 270;

  /// FFmpeg CLI flags and parameters.
  static const String _ffmpegNoStdinFlag = '-nostdin';
  static const String _ffmpegLogLevelFlag = '-loglevel';
  static const String _ffmpegLogLevelError = 'error';

  /// `ffmpeg -q:v` for YUYV-only cameras (2 = highest practical JPEG quality).
  static const String _ffmpegJpegQuality = '2';
  static const String _ffmpegOverwrite = '-y';
  static const String _ffmpegFormatFlag = '-f';
  static const String _ffmpegV4l2Demuxer = 'video4linux2';
  static const String _ffmpegInputFormatFlag = '-input_format';
  static const String _ffmpegVideoSizeFlag = '-video_size';
  static const String _ffmpegInputFlag = '-i';
  static const String _ffmpegFramesFlag = '-frames:v';
  static const String _ffmpegSingleFrame = '1';
  static const String _ffmpegCodecFlag = '-c:v';
  static const String _ffmpegStreamCopy = 'copy';
  static const String _ffmpegQualityFlag = '-q:v';
  static const String _v4l2ListFormatsFlag = '--list-formats-ext';
  static const String _v4l2ListCtrlsFlag = '--list-ctrls';
  static const String _v4l2InfoFlag = '--info';
  static const String _v4l2DeviceFlag = '--device';
  static const String _logLabel = 'LinuxV4l2Camera';

  /// Runs an external OS process and reliably terminates the child process on timeout.
  static Future<ProcessResult> _runProcessWithTermination(
    String executable,
    List<String> arguments, {
    required Duration timeout,
    bool binaryStdout = false,
  }) =>
      DesktopProcessRunner.runWithTermination(
        executable,
        arguments,
        timeout: timeout,
        binaryStdout: binaryStdout,
        logLabel: _logLabel,
      );

  static Iterable<String> _existingDevicePaths() sync* {
    if (!Platform.isLinux) return;
    for (var index = 0; index < _maxScanDevices; index++) {
      final path = '$_devicePrefix$index';
      if (File(path).existsSync()) yield path;
    }
  }

  /// Scans all `/dev/video0..63` nodes and returns all valid video capture cameras.
  static Future<List<LinuxV4l2Camera>> findAll() async {
    final existingPaths = _existingDevicePaths().toList();
    if (existingPaths.isEmpty) return const <LinuxV4l2Camera>[];
    final results = await Future.wait(existingPaths.map((path) async {
      final camera = LinuxV4l2Camera(path);
      final info = await camera.queryInfo();
      return (info != null && info.isCaptureDevice) ? camera : null;
    }));
    return List<LinuxV4l2Camera>.unmodifiable(
        results.whereType<LinuxV4l2Camera>());
  }

  /// First existing `/dev/videoN` node, or `null`.
  static LinuxV4l2Camera? find() {
    final firstPath = _existingDevicePaths().firstOrNull;
    return firstPath == null ? null : LinuxV4l2Camera(firstPath);
  }

  Future<ProcessResult> _invokeProcess(
    String executable,
    List<String> arguments, {
    required Duration timeout,
  }) {
    final runner = _processRunner;
    if (runner != null) {
      return runner(executable, arguments, timeout: timeout);
    }
    return _runProcessWithTermination(executable, arguments, timeout: timeout);
  }

  Future<ProcessResult> _runV4l2Ctl(String flagSpec) => _invokeProcess(
        _v4l2Ctl,
        <String>[_v4l2DeviceFlag, devicePath, flagSpec],
        timeout: _v4l2ProcessTimeout,
      );

  /// Queries hardware info and capabilities via `v4l2-ctl --info`.
  Future<V4l2DeviceInfo?> queryInfo() async {
    try {
      final result = await _runV4l2Ctl(_v4l2InfoFlag);
      if (result.exitCode == _exitCodeSuccess) {
        return parseV4l2Info(devicePath, result.stdout.toString());
      }
      debugPrint(
        'LinuxV4l2Camera: queryInfo failed for $devicePath (exit ${result.exitCode}): ${result.stderr}',
      );
    } on Object catch (err, st) {
      debugPrint('LinuxV4l2Camera: queryInfo error for $devicePath: $err\n$st');
    }
    return null;
  }

  Never _throwUnavailable(String detail, Object err, StackTrace st) {
    debugPrint(
        'LinuxV4l2Camera: querySizes $detail for $devicePath: $err\n$st');
    throw HardwareCaptureUnavailableException(detail);
  }

  /// Enumerates formats with `v4l2-ctl`; failures become a no-hardware reason.
  Future<V4l2CaptureSizes> querySizes() async {
    try {
      final result = await _runV4l2Ctl(_v4l2ListFormatsFlag);
      if (result.exitCode != _exitCodeSuccess) {
        throw HardwareCaptureUnavailableException(
          '$_v4l2Ctl failed for $devicePath (exit ${result.exitCode}): ${result.stderr}',
        );
      }
      return parseV4l2FormatList(result.stdout.toString());
    } on TimeoutException catch (err, st) {
      _throwUnavailable('$_v4l2Ctl timed out for $devicePath: $err', err, st);
    } on ProcessException catch (err, st) {
      _throwUnavailable(
        '$_v4l2Ctl (v4l-utils) is required to size $devicePath: ${err.message}',
        err,
        st,
      );
    } on HardwareCameraException catch (err, st) {
      debugPrint(
          'LinuxV4l2Camera: querySizes exception for $devicePath: $err\n$st');
      rethrow;
    } on Object catch (err, st) {
      _throwUnavailable(
          '$_v4l2Ctl query failed for $devicePath: $err', err, st);
    }
  }

  Future<PhysicalCameraSpec> _buildPhysicalSpec(
    LinuxV4l2Camera cam,
    V4l2CaptureSizes fallbackSizes,
    V4l2FormatSize fallbackJpeg,
    CameraLensFacing activeFacing,
  ) async {
    var camSizes = fallbackSizes;
    if (cam.devicePath != devicePath) {
      try {
        camSizes = await cam.querySizes();
      } on Object catch (err, st) {
        debugPrint(
          'LinuxV4l2Camera: auxiliary querySizes failed for ${cam.devicePath}: $err\n$st',
        );
      }
    }
    final camJpeg = camSizes.largestJpeg ?? fallbackJpeg;
    return PhysicalCameraSpec(
      cameraId: cam.devicePath,
      lensFacing: cam.devicePath == devicePath
          ? activeFacing
          : CameraLensFacing.external,
      focalLengthMm: _defaultWebcamFocalMm,
      sensorWidthMm: _defaultWebcamSensorWidthMm,
      sensorHeightMm: _defaultWebcamSensorHeightMm,
      pixelWidth: camJpeg.width,
      pixelHeight: camJpeg.height,
      equivalentFocalMm: _defaultWebcamEquivalentFocalMm,
      hasCalibratedFocalLength: false,
    );
  }

  /// Queries writable V4L2 camera controls (`v4l2-ctl --list-ctrls`) for capability gating.
  Future<V4l2ControlInventory> queryControls() async {
    try {
      final result = await _runV4l2Ctl(_v4l2ListCtrlsFlag);
      if (result.exitCode == _exitCodeSuccess) {
        final parsed = parseV4l2ControlList(result.stdout.toString());
        _probedControlsByDevice[devicePath] = parsed;
        return parsed;
      }
      debugPrint(
        'LinuxV4l2Camera: queryControls failed for $devicePath (exit ${result.exitCode}): ${result.stderr}',
      );
    } on Object catch (err, st) {
      debugPrint(
        'LinuxV4l2Camera: queryControls error for $devicePath: $err\n$st',
      );
    }
    _probedControlsByDevice[devicePath] = V4l2ControlInventory.empty;
    return V4l2ControlInventory.empty;
  }

  Future<HardwareCameraCapabilities> probe({
    List<LinuxV4l2Camera>? allCameras,
    CameraLensFacing lensFacing = CameraLensFacing.external,
  }) async {
    final info = await queryInfo();
    if (info == null || !info.isCaptureDevice) {
      return HardwareCameraCapabilities.noHardware(
        reason: '$devicePath is not a valid video capture device',
      );
    }
    final sizes = await querySizes();
    final jpeg = sizes.largestJpeg;
    if (jpeg == null) {
      return HardwareCameraCapabilities.noHardware(
        reason:
            '$devicePath lists no compatible video capture pixel format (MJPG/YUV/RGB)',
      );
    }
    final controls = await queryControls();
    final cardLabel = info.cardName.isNotEmpty ? info.cardName : devicePath;
    final physicalSpecs = <PhysicalCameraSpec>[
      for (final cam in allCameras ?? <LinuxV4l2Camera>[this])
        await _buildPhysicalSpec(cam, sizes, jpeg, lensFacing),
    ];
    final bounds = activeAutoExposureBounds;
    final evBias = controls.autoExposureBiasRange;
    final exposureCtrl = controls.exposureTime100UsRange;
    final isoCtrl = controls.isoRange;
    final evRange = evBias != null && evBias.isNonEmpty
        ? ExposureCompensationRange(
            minEv: evBias.min / _v4l2EvStopMultiplier,
            maxEv: evBias.max / _v4l2EvStopMultiplier,
            stepEv: evBias.step / _v4l2EvStopMultiplier,
          )
        : ExposureCompensationRange.zero;
    final exposureRange = exposureCtrl != null && exposureCtrl.isNonEmpty
        ? ExposureTimeRange(
            minNs: (exposureCtrl.min < bounds.effectiveMinExposure100Us
                    ? bounds.effectiveMinExposure100Us
                    : exposureCtrl.min) *
                _nanosPerHundredMicros,
            maxNs: (exposureCtrl.max > bounds.effectiveMaxExposure100Us
                    ? bounds.effectiveMaxExposure100Us
                    : exposureCtrl.max) *
                _nanosPerHundredMicros,
          )
        : ExposureTimeRange.zero;
    final resolvedIsoRange = isoCtrl != null && isoCtrl.isNonEmpty
        ? IsoRange(
            minIso: isoCtrl.min < bounds.effectiveMinIso
                ? bounds.effectiveMinIso
                : isoCtrl.min,
            maxIso: isoCtrl.max > bounds.effectiveMaxIso
                ? bounds.effectiveMaxIso
                : isoCtrl.max,
          )
        : IsoRange.zero;
    final hasFocusAbs = controls.hasFocusAbsolute;
    return HardwareCameraCapabilities(
      hasCameraHardware: true,
      supportsRawSensor: false,
      deviceMake: _deviceMake,
      deviceModel: cardLabel,
      cfaPattern: HardwareCameraCapabilities.noCfaPattern,
      sensorWidth: jpeg.width,
      sensorHeight: jpeg.height,
      lensFacing: lensFacing,
      sensorOrientation: SensorMountOrientation.deg0,
      rawResolutionMode: RawResolutionMode.none,
      cameraId: devicePath,
      activePhysicalCameraId: devicePath,
      physicalCameras: List<PhysicalCameraSpec>.unmodifiable(physicalSpecs),
      supportsFocusRegions: false,
      supportsExposureRegions: false,
      supportsAeLock: controls.hasAutoExposure,
      supportsAfLock: controls.hasAutoFocus,
      supportsManualFocus: hasFocusAbs,
      supportsFaceDetection: false,
      focusDistanceCalibration: FocusScaleCalibration.uncalibrated,
      minFocusDistanceDiopters: hasFocusAbs ? _v4l2MaxDiopters : 0.0,
      exposureCompensationRangeStops: evRange,
      exposureTimeRangeNs:
          exposureRange.isSupported ? exposureRange : ExposureTimeRange.zero,
      isoRange: resolvedIsoRange.isSupported ? resolvedIsoRange : IsoRange.zero,
      supportedLogSource: HardwareLogSource.none,
      supports10BitHdrEncode: false,
      fallbackReason:
          '$devicePath ($cardLabel) capturing ${jpeg.fourcc} ${jpeg.width}x${jpeg.height} as JPEG',
    );
  }

  Future<String> _resolveCaptureOutputPath() async {
    try {
      final cacheRoot = await getApplicationCacheDirectory();
      final captureDir = Directory('${cacheRoot.path}/$_captureSubdir');
      if (!captureDir.existsSync()) await captureDir.create(recursive: true);
      return '${captureDir.path}/$_captureFilePrefix'
          '${DateTime.now().microsecondsSinceEpoch}${NegativeKind.jpeg.fileExtension}';
    } on Object catch (err, st) {
      debugPrint('LinuxV4l2Camera: cache dir creation failed: $err\n$st');
      throw HardwareCaptureFailedException(
          code: _cacheDirErrorCode,
          message: 'Failed to initialize capture cache directory: $err');
    }
  }

  static List<String> _buildFfmpegCaptureArgs({
    required String devicePath,
    required String inputFormat,
    required V4l2FormatSize jpeg,
    required String outPath,
  }) =>
      <String>[
        _ffmpegNoStdinFlag, _ffmpegLogLevelFlag, _ffmpegLogLevelError, //
        _ffmpegOverwrite, _ffmpegFormatFlag, _ffmpegV4l2Demuxer, //
        _ffmpegInputFormatFlag, inputFormat, //
        _ffmpegVideoSizeFlag, '${jpeg.width}x${jpeg.height}', //
        _ffmpegInputFlag, devicePath, _ffmpegFramesFlag, _ffmpegSingleFrame, //
        if (jpeg.fourcc == v4l2MjpegFourcc) ...<String>[
          _ffmpegCodecFlag, _ffmpegStreamCopy, //
        ] else ...<String>[
          _ffmpegQualityFlag, _ffmpegJpegQuality, //
        ],
        outPath,
      ];

  Never _failFfmpeg(String message, Object err, StackTrace st) {
    debugPrint('LinuxV4l2Camera: $message ($err)\n$st');
    throw HardwareCaptureFailedException(code: _ffmpeg, message: message);
  }

  Future<void> _executeFfmpegCapture({
    required V4l2FormatSize jpeg,
    required String outPath,
  }) async {
    final ffmpegInputFormat = v4l2ToFfmpegInputFormat[jpeg.fourcc];
    if (ffmpegInputFormat == null) {
      throw HardwareCaptureFailedException(
        code: _ffmpeg,
        message:
            'Unsupported V4L2 pixel format for ffmpeg capture: ${jpeg.fourcc}',
      );
    }
    try {
      final result = await _invokeProcess(
        _ffmpeg,
        _buildFfmpegCaptureArgs(
          devicePath: devicePath,
          inputFormat: ffmpegInputFormat,
          jpeg: jpeg,
          outPath: outPath,
        ),
        timeout: _ffmpegProcessTimeout,
      );
      if (result.exitCode != _exitCodeSuccess ||
          !File(outPath).existsSync() ||
          File(outPath).lengthSync() == 0) {
        throw HardwareCaptureFailedException(
          code: _ffmpeg,
          message:
              'ffmpeg capture from $devicePath failed (exit ${result.exitCode}): ${result.stderr}',
        );
      }
    } on TimeoutException catch (err, st) {
      _deletePartialOutputFile(outPath);
      _failFfmpeg('ffmpeg capture from $devicePath timed out: $err', err, st);
    } on ProcessException catch (err, st) {
      _deletePartialOutputFile(outPath);
      debugPrint(
          'LinuxV4l2Camera: ffmpeg process error for $devicePath: $err\n$st');
      throw HardwareCaptureUnavailableException(
        '$_ffmpeg is required to capture from $devicePath: ${err.message}',
      );
    } on HardwareCameraException catch (err, st) {
      _deletePartialOutputFile(outPath);
      debugPrint('LinuxV4l2Camera: hardware camera exception: $err\n$st');
      rethrow;
    } on Object catch (err, st) {
      _deletePartialOutputFile(outPath);
      _failFfmpeg(
          'Unexpected failure during capture from $devicePath: $err', err, st);
    }
  }

  /// Grabs one frame at the largest JPEG-capable size into the app capture cache.
  ///
  /// Serializes access to [devicePath] so an in-flight preview grab finishes
  /// before opening the V4L2 node, and restores post-capture AE/AF on completion.
  Future<HardwareCameraPhotoPayload> captureJpeg() async {
    while (_activeStillCaptureByDevice.containsKey(devicePath)) {
      final priorStill = _activeStillCaptureByDevice[devicePath];
      if (priorStill == null) break;
      await priorStill;
    }
    final stillDone = Completer<void>();
    _activeStillCaptureByDevice[devicePath] = stillDone.future;
    try {
      await stopPreviewStream();
      final sizes = await querySizes();
      final jpeg = sizes.largestJpeg;
      if (jpeg == null) {
        throw HardwareCaptureUnavailableException(
          '$devicePath lists no compatible video capture pixel format (MJPG/YUV/RGB)',
        );
      }
      final bounds = activeAutoExposureBounds;
      if (bounds.isActive) {
        await _reconcileBoundedExposureWithDriver(bounds);
      }
      final outPath = await _resolveCaptureOutputPath();
      await _executeFfmpegCapture(jpeg: jpeg, outPath: outPath);

      return HardwareCameraPhotoPayload(
        tier: HardwareCameraCaptureTier.hardwareJpegFallback,
        width: jpeg.width,
        height: jpeg.height,
        deviceMake: _deviceMake,
        deviceModel: devicePath,
        negatives: <CapturedNegative>[
          FileNegative(path: outPath, kind: NegativeKind.jpeg),
        ],
        sensorOrientation: SensorMountOrientation.deg0,
        lensFacing: CameraLensFacing.external,
        fallbackReason:
            'V4L2 device $devicePath captured ${jpeg.fourcc} at ${jpeg.width}x${jpeg.height}',
      );
    } finally {
      await restorePostCaptureAeAfIfNeeded();
      if (identical(
          _activeStillCaptureByDevice[devicePath], stillDone.future)) {
        _activeStillCaptureByDevice.remove(devicePath);
      }
      if (!stillDone.isCompleted) {
        stillDone.complete();
      }
    }
  }

  static List<String> _buildPreviewStreamArgs({
    required String devicePath,
    required int width,
    required int height,
    required bool singleFrame,
  }) =>
      <String>[
        _ffmpegNoStdinFlag,
        _ffmpegLogLevelFlag,
        _ffmpegLogLevelError,
        _ffmpegFormatFlag,
        _ffmpegV4l2Demuxer,
        _ffmpegInputFlag,
        devicePath,
        if (singleFrame) ...<String>[
          _ffmpegFramesFlag,
          _ffmpegSingleFrame,
        ],
        _videoFilterFlag,
        'scale=$width:$height:force_original_aspect_ratio=increase,crop=$width:$height',
        _ffmpegFormatFlag,
        _rawVideoFormat,
        _pixFmtFlag,
        _rgb24PixFmt,
        _stdoutPipeTarget,
      ];

  /// Delivers a live RGB preview frame (`rgb24`) from a persistent `ffmpeg`
  /// V4L2 reader (falling back to the injected test runner in unit tests),
  /// releasing the node cleanly whenever a still capture runs.
  Future<CapturedRgbCameraFrame?> capturePreviewRgbFrame({
    required int targetWidth,
    required int targetHeight,
  }) async {
    final runner = _processRunner;
    if (runner == null && Platform.environment[_flutterTestEnvKey] == 'true') {
      return null;
    }
    if (_activeStillCaptureByDevice.containsKey(devicePath) ||
        _activePreviewByDevice.containsKey(devicePath)) {
      return null;
    }
    final w = targetWidth > 0 ? targetWidth : _defaultPreviewFallbackWidth;
    final h = targetHeight > 0 ? targetHeight : _defaultPreviewFallbackHeight;
    if (runner == null) {
      final existing = _previewStreamByDevice[devicePath];
      if (existing != null && existing.matchesGeometry(w, h)) {
        return existing.takeLatestFrame();
      }
      final previewDone = Completer<void>();
      _activePreviewByDevice[devicePath] = previewDone.future;
      try {
        if (existing != null) {
          _previewStreamByDevice.remove(devicePath);
          await existing.stop();
        }
        if (_activeStillCaptureByDevice.containsKey(devicePath)) {
          return null;
        }
        final stream = DesktopFfmpegPreviewStream(
          deviceKey: devicePath,
          executable: _ffmpeg,
          arguments: _buildPreviewStreamArgs(
            devicePath: devicePath,
            width: w,
            height: h,
            singleFrame: false,
          ),
          width: w,
          height: h,
          logLabel: _logLabel,
        );
        final started = await stream.start();
        if (started && !_activeStillCaptureByDevice.containsKey(devicePath)) {
          _previewStreamByDevice[devicePath] = stream;
          return stream.takeLatestFrame();
        }
        await stream.stop();
        return null;
      } finally {
        if (identical(_activePreviewByDevice[devicePath], previewDone.future)) {
          _activePreviewByDevice.remove(devicePath);
        }
        if (!previewDone.isCompleted) {
          previewDone.complete();
        }
      }
    }

    final previewDone = Completer<void>();
    _activePreviewByDevice[devicePath] = previewDone.future;
    final args = _buildPreviewStreamArgs(
      devicePath: devicePath,
      width: w,
      height: h,
      singleFrame: true,
    );
    try {
      final result = await runner(_ffmpeg, args, timeout: _v4l2ProcessTimeout);
      final rawStdout = result.stdout;
      final expectedBytes = w * h * _rgbBytesPerPixel;
      if (result.exitCode == _exitCodeSuccess &&
          rawStdout is List<int> &&
          rawStdout.length >= expectedBytes) {
        return CapturedRgbCameraFrame(
          width: w,
          height: h,
          rgbBytes: Uint8List.fromList(rawStdout.sublist(0, expectedBytes)),
          cameraId: devicePath,
          activePhysicalCameraId: devicePath,
        );
      }
    } on Object catch (err, st) {
      debugPrint(
        'LinuxV4l2Camera: capturePreviewRgbFrame failed for $devicePath: $err\n$st',
      );
    } finally {
      if (identical(_activePreviewByDevice[devicePath], previewDone.future)) {
        _activePreviewByDevice.remove(devicePath);
      }
      if (!previewDone.isCompleted) {
        previewDone.complete();
      }
    }
    return null;
  }

  void _deletePartialOutputFile(String path) {
    try {
      final file = File(path);
      if (file.existsSync()) {
        file.deleteSync();
      }
    } on Object catch (e, st) {
      debugPrint(
          'LinuxV4l2Camera: failed to cleanup partial file $path: $e\n$st');
    }
  }
}
