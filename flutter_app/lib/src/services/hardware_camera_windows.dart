import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:path_provider/path_provider.dart';

import '../rust/api.dart' as rust_api;
import 'filmic_bridge_service.dart';
import 'hardware_camera_models.dart';
import 'io_camera/desktop_ffmpeg_preview_stream.dart';
import 'storage_locations_io.dart' show joinStoragePath;

/// Signature for running an external process (injectable for deterministic unit testing).
typedef WindowsProcessRunner = Future<ProcessResult> Function(
  String executable,
  List<String> arguments, {
  required Duration timeout,
});

const FilmicBridgeService _windowsCameraBridge = FilmicBridgeService();

CameraLensFacing _mapWindowsRustLensFacing(rust_api.LensFacing facing) =>
    switch (facing) {
      rust_api.LensFacing.front => CameraLensFacing.front,
      rust_api.LensFacing.back => CameraLensFacing.back,
      rust_api.LensFacing.external_ => CameraLensFacing.external,
    };

/// Classifies camera lens facing (front, back, or external) from the device
/// friendly name via the Rust `capture::windows_camera` Single Source of Truth.
CameraLensFacing classifyWindowsCameraLensFacing(String name) =>
    _windowsCameraBridge.classifyWindowsCameraLensFacing(name);

/// Discovered Windows DirectShow / Media Foundation video capture device.
final class WindowsDshowDeviceInfo {
  const WindowsDshowDeviceInfo({
    required this.friendlyName,
    this.alternativeName,
    this.lensFacing,
  });

  final String friendlyName;
  final String? alternativeName;
  final CameraLensFacing? lensFacing;

  /// Canonical device identifier used with Windows Media Foundation / DirectShow.
  String get deviceId => friendlyName;
}

/// Supported pixel/codec format and resolution on a Windows DirectShow / Media Foundation camera.
final class WindowsDshowFormatOption {
  const WindowsDshowFormatOption({
    required this.codecOrPixelFormat,
    required this.width,
    required this.height,
    required this.maxFps,
  });

  final String codecOrPixelFormat;
  final int width;
  final int height;
  final double maxFps;

  int get pixelCount => width * height;
}

/// Parses Windows Media Foundation / DirectShow device enumeration output into
/// video capture devices via the Rust `capture::windows_camera` Single Source of Truth.
List<WindowsDshowDeviceInfo> parseWindowsDshowDeviceList(String output) {
  final parsed = _windowsCameraBridge.parseWindowsCameraDeviceList(output);
  return List<WindowsDshowDeviceInfo>.unmodifiable(<WindowsDshowDeviceInfo>[
    for (final dev in parsed)
      WindowsDshowDeviceInfo(
        friendlyName: dev.friendlyName,
        alternativeName: dev.alternativeName,
        lensFacing: _mapWindowsRustLensFacing(dev.lensFacing),
      ),
  ]);
}

/// Parses Windows Media Foundation / DirectShow format options into
/// [WindowsDshowFormatOption]s via the Rust `capture::windows_camera` Single Source of Truth.
List<WindowsDshowFormatOption> parseWindowsDshowOptions(String output) {
  final parsed = _windowsCameraBridge.parseWindowsCameraFormatOptions(output);
  return List<WindowsDshowFormatOption>.unmodifiable(<WindowsDshowFormatOption>[
    for (final opt in parsed)
      WindowsDshowFormatOption(
        codecOrPixelFormat: opt.codecOrPixelFormat,
        width: opt.width,
        height: opt.height,
        maxFps: opt.maxFps,
      ),
  ]);
}

/// Windows Media Foundation / DirectShow hardware camera controller (`S3`/`S5`/`S6`).
final class WindowsCameraDevice {
  WindowsCameraDevice(
    this.deviceName, {
    this.alternativeName,
    CameraLensFacing? lensFacing,
    WindowsProcessRunner? processRunner,
    Directory? captureCacheDirOverride,
  })  : lensFacing = lensFacing ?? classifyWindowsCameraLensFacing(deviceName),
        _injectedRunner = processRunner,
        _processRunner = processRunner ?? _defaultProcessRunner,
        _captureCacheDirOverride = captureCacheDirOverride;

  final String deviceName;
  final String? alternativeName;
  final CameraLensFacing lensFacing;
  final WindowsProcessRunner? _injectedRunner;
  final WindowsProcessRunner _processRunner;
  final Directory? _captureCacheDirOverride;

  static const String deviceMake = 'Windows Media Foundation';
  static const String defaultCodecFormat = 'mjpeg';
  static const int defaultSensorWidth = 1920;
  static const int defaultSensorHeight = 1080;
  static const double defaultWebcamFocalMm = 3.6;
  static const double defaultWebcamSensorWidthMm = 4.8;
  static const double defaultWebcamSensorHeightMm = 3.6;
  static const double defaultWebcamEquivalentFocalMm = 28.0;
  static const double maxFocusDiopters = 10.0;
  static const double minEvBias = -3.0;
  static const double maxEvBias = 3.0;
  static const double evBiasStep = 0.1;
  static const int minExposureTimeNs = 100000;
  static const int maxExposureTimeNs = 500000000;
  static const int minIso = 50;
  static const int maxIso = 3200;

  static const String _ffmpegExecutable = 'ffmpeg';
  static const String _ffmpegHideBannerFlag = '-hide_banner';
  static const String _ffmpegNoStdinFlag = '-nostdin';
  static const String _ffmpegLogLevelFlag = '-loglevel';
  static const String _ffmpegLogLevelError = 'error';
  static const String _ffmpegOverwriteFlag = '-y';
  static const String _powershellExecutable = 'powershell';
  static const String _flutterTestEnvKey = 'FLUTTER_TEST';
  static const String _dshowDemuxer = 'dshow';
  static const String _rawVideoFormat = 'rawvideo';
  static const String _rgb24PixFmt = 'rgb24';
  static const String _captureSubdir = 'captures';
  static const String _captureFilePrefix = 'filmic_win_';
  static const String _cacheDirErrorCode = 'CACHE_DIR_ERROR';
  static const String _captureErrorCode = 'WIN_MF_CAPTURE_ERROR';
  static const int _rgbBytesPerPixel = 3;
  static const int _exitCodeSuccess = 0;
  static const int _defaultPreviewFallbackWidth = 320;
  static const int _defaultPreviewFallbackHeight = 240;
  static const Duration _probeTimeout = Duration(seconds: 5);
  static const Duration _captureTimeout = Duration(seconds: 10);

  bool get _isTestWithoutInjectedRunner =>
      _injectedRunner == null &&
      Platform.environment[_flutterTestEnvKey] == 'true';

  static final Map<String, Future<void>> _activePreviewByDevice =
      <String, Future<void>>{};
  static final Map<String, Future<void>> _activeStillCaptureByDevice =
      <String, Future<void>>{};
  static final Map<String, DesktopFfmpegPreviewStream> _previewStreamByDevice =
      <String, DesktopFfmpegPreviewStream>{};
  static const String _logLabel = 'WindowsCameraDevice';

  /// Clears per-device in-flight preview and capture locks between unit tests.
  @visibleForTesting
  static void resetInFlightForTesting() {
    for (final stream in _previewStreamByDevice.values) {
      unawaited(stream.stop());
    }
    _previewStreamByDevice.clear();
    _activePreviewByDevice.clear();
    _activeStillCaptureByDevice.clear();
  }

  /// Stops any persistent `ffmpeg -f dshow` preview stream holding [deviceName].
  Future<void> stopPreviewStream() async {
    final active = _previewStreamByDevice.remove(deviceName);
    if (active != null) {
      await active.stop();
    }
    final inFlight = _activePreviewByDevice[deviceName];
    if (inFlight != null) {
      await inFlight;
    }
  }

  static Future<ProcessResult> _defaultProcessRunner(
    String executable,
    List<String> arguments, {
    required Duration timeout,
  }) =>
      DesktopProcessRunner.runWithTermination(
        executable,
        arguments,
        timeout: timeout,
        binaryStdout: arguments.contains('pipe:1'),
        logLabel: _logLabel,
      );

  /// Discovers all connected Windows Media Foundation / DirectShow video capture cameras.
  static Future<List<WindowsCameraDevice>> enumerateDevices({
    WindowsProcessRunner? processRunner,
    bool forcePlatformCheck = true,
  }) async {
    if (forcePlatformCheck && !Platform.isWindows) {
      return const <WindowsCameraDevice>[];
    }
    if (processRunner == null &&
        Platform.environment[_flutterTestEnvKey] == 'true') {
      return const <WindowsCameraDevice>[];
    }
    await FilmicBridgeService.ensureInitialized();
    final runner = processRunner ?? _defaultProcessRunner;
    final dshowDevices = await _discoverViaMediaFoundationProbe(runner);
    if (dshowDevices.isNotEmpty) {
      return dshowDevices;
    }
    return _discoverViaPowerShellPnp(runner);
  }

  /// Discovers all connected Windows DirectShow / Media Foundation video capture cameras.
  ///
  /// Alias for [enumerateDevices].
  static Future<List<WindowsCameraDevice>> findAll({
    WindowsProcessRunner? processRunner,
    bool forcePlatformCheck = true,
  }) =>
      enumerateDevices(
        processRunner: processRunner,
        forcePlatformCheck: forcePlatformCheck,
      );

  static Future<List<WindowsCameraDevice>> _discoverViaMediaFoundationProbe(
    WindowsProcessRunner runner,
  ) async {
    try {
      final result = await runner(
        _ffmpegExecutable,
        const <String>[
          _ffmpegHideBannerFlag,
          '-list_devices',
          'true',
          '-f',
          _dshowDemuxer,
          '-i',
          'dummy',
        ],
        timeout: _probeTimeout,
      );
      final parsed = parseWindowsDshowDeviceList(_combineProcessOutput(result));
      if (parsed.isEmpty) {
        return const <WindowsCameraDevice>[];
      }
      return List<WindowsCameraDevice>.unmodifiable(
        parsed.map(
          (info) => WindowsCameraDevice(
            info.friendlyName,
            alternativeName: info.alternativeName,
            lensFacing: info.lensFacing ??
                classifyWindowsCameraLensFacing(info.friendlyName),
            processRunner: runner,
          ),
        ),
      );
    } on Object catch (err, st) {
      debugPrint(
        'WindowsCameraDevice: Media Foundation device discovery failed: $err\n$st',
      );
      return const <WindowsCameraDevice>[];
    }
  }

  static Future<List<WindowsCameraDevice>> _discoverViaPowerShellPnp(
    WindowsProcessRunner runner,
  ) async {
    try {
      final result = await runner(
        _powershellExecutable,
        const <String>[
          '-NoProfile',
          '-Command',
          r'(Get-CimInstance Win32_PnPEntity | Where-Object { $_.PNPClass -in "Camera", "Image", "System" -and $_.Name -like "*Camera*" }).Name',
        ],
        timeout: _probeTimeout,
      );
      final stdoutStr = _decodeStdout(result.stdout);
      final parsed = _windowsCameraBridge.parseWindowsPnpCameraList(stdoutStr);
      return List<WindowsCameraDevice>.unmodifiable(
        parsed.map(
          (dev) => WindowsCameraDevice(
            dev.friendlyName,
            alternativeName: dev.alternativeName,
            lensFacing: _mapWindowsRustLensFacing(dev.lensFacing),
            processRunner: runner,
          ),
        ),
      );
    } on Object catch (err, st) {
      debugPrint(
        'WindowsCameraDevice: PowerShell PnP fallback discovery failed: $err\n$st',
      );
      return const <WindowsCameraDevice>[];
    }
  }

  static String _combineProcessOutput(ProcessResult result) =>
      '${_decodeStdout(result.stdout)}\n${result.stderr}';

  static String _decodeStdout(Object? stdoutObj) {
    if (stdoutObj is String) {
      return stdoutObj;
    }
    if (stdoutObj is List<int>) {
      return utf8.decode(stdoutObj, allowMalformed: true);
    }
    return stdoutObj?.toString() ?? '';
  }

  /// Queries supported formats and resolutions for this Windows camera device.
  Future<List<WindowsDshowFormatOption>> queryOptions() async {
    if (_isTestWithoutInjectedRunner) {
      return const <WindowsDshowFormatOption>[];
    }
    try {
      final result = await _processRunner(
        _ffmpegExecutable,
        <String>[
          _ffmpegHideBannerFlag,
          '-list_options',
          'true',
          '-f',
          _dshowDemuxer,
          '-i',
          'video=$deviceName',
        ],
        timeout: _probeTimeout,
      );
      return parseWindowsDshowOptions(_combineProcessOutput(result));
    } on Object catch (err, st) {
      debugPrint(
        'WindowsCameraDevice: queryOptions failed for $deviceName: $err\n$st',
      );
      return const <WindowsDshowFormatOption>[];
    }
  }

  WindowsDshowFormatOption _selectBestOption(
    List<WindowsDshowFormatOption> options,
  ) {
    final best = _windowsCameraBridge.selectBestWindowsCameraFormat(
      <rust_api.FrbWindowsCameraFormat>[
        for (final opt in options)
          rust_api.FrbWindowsCameraFormat(
            codecOrPixelFormat: opt.codecOrPixelFormat,
            width: opt.width,
            height: opt.height,
            maxFps: opt.maxFps,
          ),
      ],
    );
    return WindowsDshowFormatOption(
      codecOrPixelFormat: best.codecOrPixelFormat,
      width: best.width,
      height: best.height,
      maxFps: best.maxFps,
    );
  }

  /// Probes capabilities for this Windows camera and builds [HardwareCameraCapabilities].
  Future<HardwareCameraCapabilities> probe({
    List<WindowsCameraDevice>? allCameras,
    CameraLensFacing? lensFacing,
  }) async {
    final effectiveLensFacing = lensFacing ?? this.lensFacing;
    final options = await queryOptions();
    final best = _selectBestOption(options);
    final camerasToEnumerate = allCameras ?? <WindowsCameraDevice>[this];
    final physicalSpecs = <PhysicalCameraSpec>[
      for (final cam in camerasToEnumerate)
        PhysicalCameraSpec(
          cameraId: cam.deviceName,
          lensFacing: cam.deviceName == deviceName
              ? effectiveLensFacing
              : cam.lensFacing,
          focalLengthMm: defaultWebcamFocalMm,
          sensorWidthMm: defaultWebcamSensorWidthMm,
          sensorHeightMm: defaultWebcamSensorHeightMm,
          pixelWidth: best.width,
          pixelHeight: best.height,
          equivalentFocalMm: defaultWebcamEquivalentFocalMm,
          minFocusDistanceDiopters: 0.0,
          hasCalibratedFocalLength: false,
        ),
    ];

    return HardwareCameraCapabilities(
      hasCameraHardware: true,
      supportsRawSensor: false,
      cameraId: deviceName,
      activePhysicalCameraId: deviceName,
      deviceMake: deviceMake,
      deviceModel: deviceName,
      cfaPattern: HardwareCameraCapabilities.noCfaPattern,
      sensorWidth: best.width,
      sensorHeight: best.height,
      lensFacing: effectiveLensFacing,
      sensorOrientation: SensorMountOrientation.deg0,
      rawResolutionMode: RawResolutionMode.none,
      physicalCameras: List<PhysicalCameraSpec>.unmodifiable(physicalSpecs),
      supportsFocusRegions: false,
      supportsExposureRegions: false,
      supportsAeLock: false,
      supportsAfLock: false,
      supportsManualFocus: false,
      supportsFaceDetection: false,
      focusDistanceCalibration: FocusScaleCalibration.uncalibrated,
      minFocusDistanceDiopters: 0.0,
      exposureCompensationRangeStops: ExposureCompensationRange.zero,
      exposureTimeRangeNs: ExposureTimeRange.zero,
      isoRange: IsoRange.zero,
      supportedLogSource: HardwareLogSource.none,
      supports10BitHdrEncode: false,
      fallbackReason:
          'Windows Media Foundation / DirectShow device "$deviceName" capturing ${best.codecOrPixelFormat} ${best.width}x${best.height} as JPEG',
    );
  }

  /// DirectShow `ffmpeg` capture exposes no hardware AF/AE region transport;
  /// returns `false` honestly so callers use software Zone V spot metering.
  Future<bool> setFocusMeteringPoint({
    required double normX,
    required double normY,
    bool continuousTracking = false,
  }) async =>
      false;

  /// DirectShow `ffmpeg` capture exposes no hardware EV bias transport.
  Future<bool> setExposureBias(double evStops) async => false;

  /// DirectShow `ffmpeg` capture exposes no hardware AE/AF lock transport.
  Future<bool> setAeAfLock({required bool locked}) async => false;

  /// DirectShow `ffmpeg` capture exposes no hardware white-balance lock transport.
  Future<bool> setWhiteBalanceLock({required bool locked}) async => false;

  /// DirectShow `ffmpeg` capture exposes no hardware shutter half-press lock.
  Future<bool> prepareShutterHalfPress() async => false;

  /// No-op post-capture restore (no hardware 3A lock held on DirectShow).
  Future<void> restorePostCaptureAeAfIfNeeded() async {}

  /// DirectShow `ffmpeg` capture exposes no hardware manual focus transport.
  Future<bool> setManualFocus(double focusDioptersOrNorm) async => false;

  /// DirectShow `ffmpeg` capture exposes no hardware manual SS/ISO transport.
  Future<bool> setManualExposure({
    required int exposureTimeNs,
    required int iso,
  }) async =>
      false;

  Future<String> _resolveCaptureOutputPath() async {
    try {
      final cacheRoot =
          _captureCacheDirOverride ?? await getApplicationCacheDirectory();
      final captureDir = Directory(
        joinStoragePath(cacheRoot.path, _captureSubdir),
      );
      if (!captureDir.existsSync()) {
        await captureDir.create(recursive: true);
      }
      return joinStoragePath(
        captureDir.path,
        '$_captureFilePrefix'
        '${DateTime.now().microsecondsSinceEpoch}'
        '${NegativeKind.jpeg.fileExtension}',
      );
    } on Object catch (err, st) {
      debugPrint('WindowsCameraDevice: cache dir creation failed: $err\n$st');
      throw HardwareCaptureFailedException(
        code: _cacheDirErrorCode,
        message: 'Failed to initialize Windows capture cache directory: $err',
      );
    }
  }

  /// Captures a full-resolution JPEG negative via Windows DirectShow (`S6`).
  ///
  /// Serializes access to [deviceName] so an in-flight preview grab completes
  /// before spawning `ffmpeg -f dshow`, and restores post-capture AE/AF state.
  Future<HardwareCameraPhotoPayload> captureJpeg() async {
    if (_isTestWithoutInjectedRunner) {
      throw const HardwareCaptureFailedException(
        code: 'TEST_NO_RUNNER',
        message:
            'Windows process execution is disabled in tests without an injected runner',
      );
    }
    while (_activeStillCaptureByDevice.containsKey(deviceName)) {
      final priorStill = _activeStillCaptureByDevice[deviceName];
      if (priorStill == null) break;
      await priorStill;
    }
    final stillDone = Completer<void>();
    _activeStillCaptureByDevice[deviceName] = stillDone.future;
    try {
      await stopPreviewStream();
      final options = await queryOptions();
      final best = _selectBestOption(options);
      final outPath = await _resolveCaptureOutputPath();
      final result = await _processRunner(
        _ffmpegExecutable,
        <String>[
          _ffmpegNoStdinFlag,
          _ffmpegLogLevelFlag,
          _ffmpegLogLevelError,
          _ffmpegOverwriteFlag,
          '-f',
          _dshowDemuxer,
          '-video_size',
          '${best.width}x${best.height}',
          '-i',
          'video=$deviceName',
          '-frames:v',
          '1',
          outPath,
        ],
        timeout: _captureTimeout,
      );
      if (result.exitCode != _exitCodeSuccess ||
          !File(outPath).existsSync() ||
          File(outPath).lengthSync() == 0) {
        throw HardwareCaptureFailedException(
          code: _captureErrorCode,
          message:
              'Windows Media Foundation capture from "$deviceName" failed (exit ${result.exitCode}): ${result.stderr}',
        );
      }
      return HardwareCameraPhotoPayload(
        tier: HardwareCameraCaptureTier.hardwareJpegFallback,
        width: best.width,
        height: best.height,
        deviceMake: deviceMake,
        deviceModel: deviceName,
        negatives: <CapturedNegative>[
          FileNegative(path: outPath, kind: NegativeKind.jpeg),
        ],
        sensorOrientation: SensorMountOrientation.deg0,
        lensFacing: lensFacing,
        fallbackReason:
            'Windows device "$deviceName" captured ${best.codecOrPixelFormat} at ${best.width}x${best.height}',
      );
    } finally {
      await restorePostCaptureAeAfIfNeeded();
      if (identical(
          _activeStillCaptureByDevice[deviceName], stillDone.future)) {
        _activeStillCaptureByDevice.remove(deviceName);
      }
      if (!stillDone.isCompleted) {
        stillDone.complete();
      }
    }
  }

  static List<String> _buildPreviewArgs({
    required String deviceName,
    required int width,
    required int height,
    required bool singleFrame,
  }) =>
      <String>[
        _ffmpegNoStdinFlag,
        _ffmpegLogLevelFlag,
        _ffmpegLogLevelError,
        '-f',
        _dshowDemuxer,
        '-i',
        'video=$deviceName',
        if (singleFrame) ...<String>['-frames:v', '1'],
        '-vf',
        'scale=$width:$height:force_original_aspect_ratio=increase,crop=$width:$height',
        '-f',
        _rawVideoFormat,
        '-pix_fmt',
        _rgb24PixFmt,
        'pipe:1',
      ];

  /// Delivers a live RGB preview frame (`rgb24`) from a persistent `ffmpeg -f dshow`
  /// stream (using the injected test runner in unit tests), releasing the device
  /// node cleanly before still captures.
  Future<CapturedRgbCameraFrame?> capturePreviewRgbFrame({
    required int targetWidth,
    required int targetHeight,
  }) async {
    if (_isTestWithoutInjectedRunner) {
      return null;
    }
    if (_activeStillCaptureByDevice.containsKey(deviceName) ||
        _activePreviewByDevice.containsKey(deviceName)) {
      return null;
    }
    final w = targetWidth > 0 ? targetWidth : _defaultPreviewFallbackWidth;
    final h = targetHeight > 0 ? targetHeight : _defaultPreviewFallbackHeight;
    if (_injectedRunner == null) {
      final existing = _previewStreamByDevice[deviceName];
      if (existing != null && existing.matchesGeometry(w, h)) {
        return existing.takeLatestFrame();
      }
      final previewDone = Completer<void>();
      _activePreviewByDevice[deviceName] = previewDone.future;
      try {
        if (existing != null) {
          _previewStreamByDevice.remove(deviceName);
          await existing.stop();
        }
        if (_activeStillCaptureByDevice.containsKey(deviceName)) {
          return null;
        }
        final stream = DesktopFfmpegPreviewStream(
          deviceKey: deviceName,
          executable: _ffmpegExecutable,
          arguments: _buildPreviewArgs(
            deviceName: deviceName,
            width: w,
            height: h,
            singleFrame: false,
          ),
          width: w,
          height: h,
          logLabel: _logLabel,
        );
        final started = await stream.start();
        if (started && !_activeStillCaptureByDevice.containsKey(deviceName)) {
          _previewStreamByDevice[deviceName] = stream;
          return stream.takeLatestFrame();
        }
        await stream.stop();
        return null;
      } finally {
        if (identical(_activePreviewByDevice[deviceName], previewDone.future)) {
          _activePreviewByDevice.remove(deviceName);
        }
        if (!previewDone.isCompleted) {
          previewDone.complete();
        }
      }
    }

    final previewDone = Completer<void>();
    _activePreviewByDevice[deviceName] = previewDone.future;
    try {
      final result = await _processRunner(
        _ffmpegExecutable,
        _buildPreviewArgs(
          deviceName: deviceName,
          width: w,
          height: h,
          singleFrame: true,
        ),
        timeout: _probeTimeout,
      );
      final rawStdout = result.stdout;
      final expectedBytes = w * h * _rgbBytesPerPixel;
      if (result.exitCode == _exitCodeSuccess &&
          rawStdout is List<int> &&
          rawStdout.length >= expectedBytes) {
        return CapturedRgbCameraFrame(
          width: w,
          height: h,
          rgbBytes: Uint8List.fromList(rawStdout.sublist(0, expectedBytes)),
          cameraId: deviceName,
          activePhysicalCameraId: deviceName,
        );
      }
    } on Object catch (err, st) {
      debugPrint(
        'WindowsCameraDevice: capturePreviewRgbFrame failed for $deviceName: $err\n$st',
      );
    } finally {
      if (identical(_activePreviewByDevice[deviceName], previewDone.future)) {
        _activePreviewByDevice.remove(deviceName);
      }
      if (!previewDone.isCompleted) {
        previewDone.complete();
      }
    }
    return null;
  }
}
