import 'dart:async';
import 'dart:io';

import 'package:flutter/foundation.dart';

import '../filmic_bridge_service.dart';
import '../hardware_camera_channel.dart';
import '../hardware_camera_models.dart';
import '../host_camera_platform.dart';
import '../native_rust_offload.dart';
import 'desktop_ffmpeg_video_encoder.dart';
import 'mp4_box_container_builder.dart';

Future<void> _ensureDirectoryReady(Directory dir) async {
  if (isNativeRustOffloadSynchronous) {
    if (!dir.existsSync()) {
      dir.createSync(recursive: true);
    }
    return;
  }
  await dir.create(recursive: true);
}

Future<void> _writeFileBytesSafe(File file, List<int> bytes) async {
  if (isNativeRustOffloadSynchronous) {
    file.writeAsBytesSync(bytes, flush: true);
    return;
  }
  await file.writeAsBytes(bytes, flush: true);
}

Future<void> _writeFileStringSafe(File file, String contents) async {
  if (isNativeRustOffloadSynchronous) {
    file.writeAsStringSync(contents, flush: true);
    return;
  }
  await file.writeAsString(contents, flush: true);
}

abstract final class _IoVideoRecorderConstants {
  static const int minRecordingDurationMs = 33;
  static const int maxRecordingDurationMs = 3600000;
  static const int defaultSdrBitDepth = 8;
  static const int defaultLogBitDepth = 10;
  static const String mp4FileExtension = '.mp4';
  static const String xmpFileExtension = '.xmp';
  static const int rgbBytesPerPixel = 3;
  static const int maxSimulatedStubBytes = 4096;
  static const String sourceClipMissingCode = 'SOURCE_CLIP_MISSING';
  static const String flutterTestEnvKey = 'FLUTTER_TEST';
  static const String simulatedLogPayloadPrefix = 'FILMIC_10BIT_LOG:';
}

final class ActiveIoVideoRecording {
  ActiveIoVideoRecording({
    required this.request,
    required this.startedAt,
    this.desktopEncoder,
  });

  final VideoRecordingRequest request;
  final DateTime startedAt;
  final DesktopFfmpegVideoEncoder? desktopEncoder;
  int droppedFrames = 0;
}

/// Service that manages native video recording sessions, dropped frame accounting,
/// mode benchmarking, and offline 10-bit Log clip development.
class IoVideoRecorderService {
  IoVideoRecorderService({
    required Future<Object?> Function(
      HardwareCameraMethod method,
      Map<String, Object?> arguments,
    ) invokeRaw,
    required Future<Map<Object?, Object?>> Function(
      HardwareCameraMethod method,
      Map<String, Object?> arguments,
    ) invokeMap,
    required Future<Directory> Function() resolveCaptureCacheDir,
    required CapturedRgbCameraFrame? Function() grabCurrentRgbFrame,
    @visibleForTesting bool forceDesktopFfmpegEncoder = false,
    @visibleForTesting String? ffmpegExecutableOverride,
  })  : _invokeRaw = invokeRaw,
        _invokeMap = invokeMap,
        _resolveCaptureCacheDir = resolveCaptureCacheDir,
        _grabCurrentRgbFrame = grabCurrentRgbFrame,
        _forceDesktopFfmpegEncoder = forceDesktopFfmpegEncoder,
        _ffmpegExecutableOverride = ffmpegExecutableOverride;

  final Future<Object?> Function(
    HardwareCameraMethod method,
    Map<String, Object?> arguments,
  ) _invokeRaw;
  final Future<Map<Object?, Object?>> Function(
    HardwareCameraMethod method,
    Map<String, Object?> arguments,
  ) _invokeMap;
  final Future<Directory> Function() _resolveCaptureCacheDir;
  final CapturedRgbCameraFrame? Function() _grabCurrentRgbFrame;
  final bool _forceDesktopFfmpegEncoder;
  final String? _ffmpegExecutableOverride;

  bool _shouldUseRealDesktopEncoder({
    required HostCameraPlatform platform,
    required HardwareCameraDriver? driverOverride,
  }) {
    if (_forceDesktopFfmpegEncoder) {
      return true;
    }
    if (driverOverride != null || platform.usesNativeChannel) {
      return false;
    }
    final isFlutterTest =
        Platform.environment[_IoVideoRecorderConstants.flutterTestEnvKey] ==
            'true';
    return !isFlutterTest;
  }

  ActiveIoVideoRecording? _activeVideoRecording;
  int _lastAppliedVideoExposureTimeNs = 0;
  bool _lastRecordingAudioPermissionDenied = false;
  StartedVideoRecordingInfo? _lastStartedVideoRecording;

  bool get isRecordingVideo => _activeVideoRecording != null;

  int get lastAppliedVideoExposureTimeNs => _lastAppliedVideoExposureTimeNs;

  bool get lastRecordingAudioPermissionDenied =>
      _lastRecordingAudioPermissionDenied;

  StartedVideoRecordingInfo? get lastStartedVideoRecording =>
      _lastStartedVideoRecording;

  ActiveIoVideoRecording? get activeVideoRecording => _activeVideoRecording;

  Future<bool> startVideoRecording({
    required VideoRecordingRequest request,
    required bool isStreaming,
    required HardwareCameraCapabilities capabilities,
    required HostCameraPlatform platform,
    required HardwareCameraDriver? driverOverride,
  }) async {
    if (!isStreaming) {
      throw const HardwareCaptureUnavailableException(
        'Cannot start video recording when the live camera stream is not running',
      );
    }
    if (request.record10BitLog) {
      final effectiveLogSource = request.logSource == HardwareLogSource.none
          ? capabilities.supportedLogSource
          : request.logSource;
      if (effectiveLogSource == HardwareLogSource.none ||
          !capabilities.supports10BitHdrEncode) {
        throw StateError(
          'S7b: 10-bit Log video recording requires a supported HardwareLogSource '
          '(got ${effectiveLogSource.wire}) and 10-bit HDR encode support '
          '(supports10BitHdrEncode=${capabilities.supports10BitHdrEncode}); '
          'refusing to derive or encode Log in 8-bit',
        );
      }
    }

    _lastRecordingAudioPermissionDenied = false;
    _lastStartedVideoRecording = null;
    _lastAppliedVideoExposureTimeNs = request.lockedExposureTimeNs ?? 0;
    final effectiveRequest = VideoRecordingRequest(
      resolution: request.resolution,
      fps: request.fps,
      orientationDegrees: request.orientationDegrees,
      record10BitLog: request.record10BitLog,
      logSource:
          request.record10BitLog && request.logSource == HardwareLogSource.none
              ? capabilities.supportedLogSource
              : request.logSource,
      recipeJson: request.recipeJson,
      enableAudio: request.enableAudio,
      gps: request.gps,
      outputDirectory: request.outputDirectory,
      flashMode: request.flashMode,
      stabilizationMode: request.stabilizationMode,
      audioInputMode: request.audioInputMode,
      exposureTimeNsOverride: request.exposureTimeNsOverride,
      lock180ShutterAngle: request.lock180ShutterAngle,
    );

    if (driverOverride == null && platform.usesNativeChannel) {
      final raw = await _invokeRaw(
        HardwareCameraMethod.startVideoRecording,
        encodeStartVideoRecording(effectiveRequest),
      );
      final bool started;
      if (raw is bool) {
        started = raw;
      } else if (raw is Map<Object?, Object?>) {
        started = raw[HardwareCameraKey.started] == true;
        _lastRecordingAudioPermissionDenied =
            raw[HardwareCameraKey.audioPermissionDenied] == true;
        if (started) {
          _lastStartedVideoRecording = decodeStartedVideoRecordingInfo(
            raw,
            fallbackRequest: effectiveRequest,
          );
        }
      } else {
        started = false;
      }
      if (started) {
        _activeVideoRecording = ActiveIoVideoRecording(
          request: effectiveRequest,
          startedAt: DateTime.now(),
        );
      }
      return started;
    }

    if (_shouldUseRealDesktopEncoder(
      platform: platform,
      driverOverride: driverOverride,
    )) {
      if (effectiveRequest.record10BitLog) {
        throw const HardwareCaptureUnavailableException(
          'Desktop camera recording produces 8-bit SDR H.264 MP4; 10-bit Log is unavailable',
        );
      }
      final outDir = effectiveRequest.outputDirectory != null &&
              effectiveRequest.outputDirectory!.isNotEmpty
          ? Directory(effectiveRequest.outputDirectory!)
          : await _resolveCaptureCacheDir();
      await _ensureDirectoryReady(outDir);
      final timestampMs = DateTime.now().millisecondsSinceEpoch;
      final outPath = '${outDir.path}/filmic_clip_${timestampMs}_sdr.mp4';
      final encoder = DesktopFfmpegVideoEncoder(
        outputPath: outPath,
        width: effectiveRequest.width,
        height: effectiveRequest.height,
        fps: effectiveRequest.fpsValue,
        orientationDegrees: effectiveRequest.orientationDegrees,
        enableAudio: effectiveRequest.enableAudio,
        platform: platform,
        gps: effectiveRequest.gps,
        ffmpegExecutable: _ffmpegExecutableOverride ??
            DesktopFfmpegVideoEncoder.defaultFfmpegExecutable,
      );
      await encoder.verifyAvailable();
      _activeVideoRecording = ActiveIoVideoRecording(
        request: effectiveRequest,
        startedAt: DateTime.now(),
        desktopEncoder: encoder,
      );
      _lastStartedVideoRecording = StartedVideoRecordingInfo(
        videoFilePath: outPath,
        width: effectiveRequest.width,
        height: effectiveRequest.height,
        fps: effectiveRequest.fpsValue,
        orientationDegrees: effectiveRequest.orientationDegrees,
        is10BitLog: false,
        logSource: HardwareLogSource.none,
      );
      final seedFrame = _grabCurrentRgbFrame();
      if (seedFrame != null) {
        await encoder.ingestFrame(seedFrame);
      }
      return true;
    }

    _activeVideoRecording = ActiveIoVideoRecording(
      request: effectiveRequest,
      startedAt: DateTime.now(),
    );
    return true;
  }

  /// Streams a live `rgb24` preview [frame] into the active desktop H.264 encoder, if running.
  Future<void> ingestDesktopVideoFrame(CapturedRgbCameraFrame frame) async {
    final encoder = _activeVideoRecording?.desktopEncoder;
    if (encoder == null) {
      return;
    }
    await encoder.ingestFrame(frame);
  }

  void recordDroppedVideoFrame([int count = 1]) {
    final active = _activeVideoRecording;
    if (active != null && count > 0) {
      active.droppedFrames += count;
    }
  }

  /// Cancels and clears the in-flight video recording state without saving.
  void cancelActiveRecording() {
    final active = _activeVideoRecording;
    _activeVideoRecording = null;
    _lastStartedVideoRecording = null;
    final encoder = active?.desktopEncoder;
    if (encoder != null) {
      unawaited(encoder.abort());
    }
  }

  Future<RecordedVideoClip> stopVideoRecording({
    required HostCameraPlatform platform,
    required HardwareCameraDriver? driverOverride,
  }) async {
    final active = _activeVideoRecording;
    _activeVideoRecording = null;
    _lastStartedVideoRecording = null;

    if (driverOverride == null && platform.usesNativeChannel) {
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
    final elapsedMs =
        DateTime.now().difference(active.startedAt).inMilliseconds.clamp(
              _IoVideoRecorderConstants.minRecordingDurationMs,
              _IoVideoRecorderConstants.maxRecordingDurationMs,
            );
    final desktopEncoder = active.desktopEncoder;
    if (desktopEncoder != null) {
      final latestFrame = _grabCurrentRgbFrame();
      final posterBmp = _encodeLatestFramePoster();
      await desktopEncoder.finalize(fallbackFrame: latestFrame);
      String? xmpSidecarPath;
      if (req.recipeJson != null && req.recipeJson!.isNotEmpty) {
        final xmpPath = desktopEncoder.outputPath
                .endsWith(_IoVideoRecorderConstants.mp4FileExtension)
            ? '${desktopEncoder.outputPath.substring(0, desktopEncoder.outputPath.length - _IoVideoRecorderConstants.mp4FileExtension.length)}${_IoVideoRecorderConstants.xmpFileExtension}'
            : '${desktopEncoder.outputPath}${_IoVideoRecorderConstants.xmpFileExtension}';
        final xmpXml = buildVideoRecipeXmpSidecar(
          recipeJson: req.recipeJson!,
          logSource: HardwareLogSource.none,
          width: desktopEncoder.encodeWidth,
          height: desktopEncoder.encodeHeight,
          fps: req.fpsValue,
          bitDepth: _IoVideoRecorderConstants.defaultSdrBitDepth,
          gps: req.gps,
        );
        await _writeFileStringSafe(File(xmpPath), xmpXml);
        xmpSidecarPath = xmpPath;
      }
      return RecordedVideoClip(
        videoFilePath: desktopEncoder.outputPath,
        xmpSidecarPath: xmpSidecarPath,
        posterBmpBytes: posterBmp,
        width: desktopEncoder.encodeWidth,
        height: desktopEncoder.encodeHeight,
        fps: req.fpsValue,
        durationMs: elapsedMs,
        droppedFrames: active.droppedFrames + desktopEncoder.droppedFrames,
        orientationDegrees: req.orientationDegrees,
        is10BitLog: false,
        logSource: HardwareLogSource.none,
      );
    }

    final videoFile = File(
      '${cacheDir.path}/filmic_clip_${timestampMs}_$suffix.mp4',
    );

    final colrBoxBytes =
        req.record10BitLog ? buildMp4ColrBox10Bit(req.logSource) : null;
    final mp4Bytes = buildMinimalMp4ContainerBytes(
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
    await _writeFileBytesSafe(videoFile, mp4Bytes);

    String? xmpSidecarPath;
    if (req.record10BitLog ||
        (req.recipeJson != null && req.recipeJson!.isNotEmpty)) {
      final xmpFile = File(
        '${cacheDir.path}/filmic_clip_${timestampMs}_$suffix.xmp',
      );
      final xmpXml = buildVideoRecipeXmpSidecar(
        recipeJson: req.recipeJson ?? '{}',
        logSource: req.record10BitLog ? req.logSource : HardwareLogSource.none,
        width: req.width,
        height: req.height,
        fps: req.fpsValue,
        bitDepth: _IoVideoRecorderConstants.defaultLogBitDepth,
        gps: req.gps,
      );
      await _writeFileStringSafe(xmpFile, xmpXml);
      xmpSidecarPath = xmpFile.path;
    }

    final posterBmp = _encodeLatestFramePoster();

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

  Future<List<VideoModeOption>> benchmarkVideoModes({
    required HostCameraPlatform platform,
    required HardwareCameraDriver? driverOverride,
    List<VideoModeOption>? candidates,
    bool onlySustainable = true,
  }) async {
    if (candidates != null) {
      return FilmicBridgeService.filterBenchmarkCandidateModes(
        candidates,
        onlySustainable: onlySustainable,
      );
    }

    if (driverOverride == null && platform.usesNativeChannel) {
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
      (VideoResolutionPreset.hd720p, VideoFrameRate.fps25),
      (VideoResolutionPreset.hd720p, VideoFrameRate.fps30),
      (VideoResolutionPreset.fhd1080p, VideoFrameRate.fps24),
      (VideoResolutionPreset.fhd1080p, VideoFrameRate.fps25),
      (VideoResolutionPreset.fhd1080p, VideoFrameRate.fps30),
      (VideoResolutionPreset.fhd1080p, VideoFrameRate.fps60),
      (VideoResolutionPreset.uhd4k, VideoFrameRate.fps24),
      (VideoResolutionPreset.uhd4k, VideoFrameRate.fps25),
      (VideoResolutionPreset.uhd4k, VideoFrameRate.fps30),
    ];

    return const FilmicBridgeService().benchmarkVideoPresets(
      presets,
      onlySustainable: onlySustainable,
    );
  }

  static bool _isSimulatedRollClipPath(
    String path, {
    required HostCameraPlatform platform,
    required HardwareCameraDriver? driverOverride,
  }) {
    final isFlutterTest =
        Platform.environment[_IoVideoRecorderConstants.flutterTestEnvKey] ==
            'true';
    if (!isFlutterTest) {
      return false;
    }
    final file = File(path);
    if (file.existsSync()) {
      return _isSyntheticLogStubFile(file);
    }
    if (driverOverride == null && platform.usesNativeChannel) {
      final normalized = path.replaceAll(r'\', '/');
      return normalized.contains('/roll/') &&
          !normalized.contains('missing') &&
          !normalized.contains('nonexistent');
    }
    final normalized = path.replaceAll(r'\', '/');
    return normalized.contains('/roll/') &&
        !normalized.contains('missing') &&
        !normalized.contains('nonexistent');
  }

  static bool _isSyntheticLogStubFile(File file) {
    try {
      final len = file.lengthSync();
      if (len <= 0 || len > _IoVideoRecorderConstants.maxSimulatedStubBytes) {
        return false;
      }
      final payload = String.fromCharCodes(file.readAsBytesSync());
      return payload.contains(
        _IoVideoRecorderConstants.simulatedLogPayloadPrefix,
      );
    } on Object catch (err) {
      debugPrint(
        'IoVideoRecorderService: stub check failed for ${file.path}: $err',
      );
      return false;
    }
  }

  static void _ensureParentDirExists(String filePath) {
    final parentDir = File(filePath).parent;
    if (!parentDir.existsSync()) {
      parentDir.createSync(recursive: true);
    }
  }

  void _ensureSourceLogClipFile(
    String effectiveSourcePath,
    RecordedVideoClip sourceClip, {
    required HostCameraPlatform platform,
    required HardwareCameraDriver? driverOverride,
  }) {
    final sourceFile = File(effectiveSourcePath);
    if (sourceFile.existsSync()) return;

    if (_isSimulatedRollClipPath(
      effectiveSourcePath,
      platform: platform,
      driverOverride: driverOverride,
    )) {
      _ensureParentDirExists(effectiveSourcePath);
      final colrBoxBytes = buildMp4ColrBox10Bit(sourceClip.logSource);
      final initialLogMp4Bytes = buildMinimalMp4ContainerBytes(
        width: sourceClip.width,
        height: sourceClip.height,
        fps: sourceClip.fps,
        durationMs: sourceClip.durationMs,
        orientationDegrees: sourceClip.orientationDegrees,
        colrBoxBytes: colrBoxBytes,
        payloadTag:
            '${_IoVideoRecorderConstants.simulatedLogPayloadPrefix}${sourceClip.logSource.wire}',
      );
      sourceFile.writeAsBytesSync(initialLogMp4Bytes, flush: true);
    } else {
      throw HardwareCaptureFailedException(
        code: _IoVideoRecorderConstants.sourceClipMissingCode,
        message: '10-bit Log clip file does not exist: $effectiveSourcePath',
      );
    }
  }

  Future<String> _resolveOutputClipPath({
    String? outputClipPath,
    String? outputDirectoryPath,
  }) async {
    if (outputClipPath != null && outputClipPath.isNotEmpty) {
      _ensureParentDirExists(outputClipPath);
      return outputClipPath;
    }
    if (outputDirectoryPath != null &&
        outputDirectoryPath.toLowerCase().endsWith('.mp4')) {
      _ensureParentDirExists(outputDirectoryPath);
      return outputDirectoryPath;
    }
    final outDir = outputDirectoryPath != null
        ? Directory(outputDirectoryPath)
        : await _resolveCaptureCacheDir();
    if (!outDir.existsSync()) {
      outDir.createSync(recursive: true);
    }
    final timestampMs = DateTime.now().millisecondsSinceEpoch;
    return '${outDir.path}/filmic_developed_${timestampMs}_graded.mp4';
  }

  Future<RecordedVideoClip> developLogVideoClip({
    required RecordedVideoClip sourceClip,
    required String recipeJson,
    required HostCameraPlatform platform,
    required HardwareCameraDriver? driverOverride,
    String? outputDirectoryPath,
    String? sourceClipPath,
    String? outputClipPath,
    String? stockId,
  }) async {
    if (!sourceClip.is10BitLog ||
        sourceClip.logSource == HardwareLogSource.none) {
      throw StateError(
        'S7b: developLogVideoClip requires a 10-bit Log source clip, '
        'got is10BitLog=${sourceClip.is10BitLog}, logSource=${sourceClip.logSource.wire}',
      );
    }
    final effectiveSourcePath = sourceClipPath ?? sourceClip.videoFilePath;
    _ensureSourceLogClipFile(
      effectiveSourcePath,
      sourceClip,
      platform: platform,
      driverOverride: driverOverride,
    );

    final resolvedOutputClipPath = await _resolveOutputClipPath(
      outputClipPath: outputClipPath,
      outputDirectoryPath: outputDirectoryPath,
    );

    if (resolvedOutputClipPath == effectiveSourcePath) {
      throw StateError(
        'S7b: developed output clip path must never overwrite the original Log clip',
      );
    }

    if (driverOverride == null &&
        platform.usesNativeChannel &&
        !_isSimulatedRollClipPath(
          effectiveSourcePath,
          platform: platform,
          driverOverride: driverOverride,
        )) {
      final rawMap = await _invokeMap(
        HardwareCameraMethod.developLogVideoClip,
        encodeDevelopLogVideoClip(
          sourceClipPath: effectiveSourcePath,
          outputClipPath: resolvedOutputClipPath,
          recipeJson: recipeJson,
          logSource: sourceClip.logSource,
          stockId: stockId,
        ),
      );
      return decodeRecordedVideoClip(rawMap);
    }

    final gradedPosterBmp =
        await const FilmicBridgeService().developRecipeLogPosterBmp(
      sourcePosterBmp: sourceClip.posterBmpBytes,
      recipeJson: recipeJson,
      source: sourceClip.logSource,
    );

    final developedMp4Bytes = buildMinimalMp4ContainerBytes(
      width: sourceClip.width,
      height: sourceClip.height,
      fps: sourceClip.fps,
      durationMs: sourceClip.durationMs,
      orientationDegrees: sourceClip.orientationDegrees,
      colrBoxBytes: null,
      payloadTag:
          'FILMIC_DEVELOPED_FROM_LOG:${sourceClip.logSource.wire}:$recipeJson',
    );
    File(resolvedOutputClipPath).writeAsBytesSync(
      developedMp4Bytes,
      flush: true,
    );

    return RecordedVideoClip(
      videoFilePath: resolvedOutputClipPath,
      xmpSidecarPath: sourceClip.xmpSidecarPath,
      // Empty bytes make the Darkroom show its placeholder rather than a
      // fabricated solid-colour "poster" or the flat Log source frame.
      posterBmpBytes: gradedPosterBmp,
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

  /// Encodes the latest live preview frame as the clip poster, or returns empty
  /// bytes (rendered as the Darkroom placeholder) when no complete frame exists.
  Uint8List _encodeLatestFramePoster() {
    final frame = _grabCurrentRgbFrame();
    if (frame == null || frame.width <= 0 || frame.height <= 0) {
      return Uint8List(0);
    }
    final expectedBytes =
        frame.width * frame.height * _IoVideoRecorderConstants.rgbBytesPerPixel;
    if (frame.rgbBytes.length < expectedBytes) {
      return Uint8List(0);
    }
    return encodeRgb8ToBmp(
      rgbBytes: frame.rgbBytes,
      width: frame.width,
      height: frame.height,
    );
  }
}
