part of 'camera_feed_io.dart';

const int _mp4HeaderProbeBytes = 12;
const int _mp4FtypBoxTypeOffset = 4;
const List<int> _mp4FtypAsciiTag = <int>[0x66, 0x74, 0x79, 0x70];
const int _desktopRecoveredClipFallbackDurationMs = 1000;
const Duration _desktopFfprobeTimeout = Duration(seconds: 6);
const int _desktopInspectPosterMaxEdge = 640;

int _parseFfprobeFrameRate(String? raw) {
  if (raw == null || raw.trim().isEmpty) {
    return 0;
  }
  final trimmed = raw.trim();
  final parts = trimmed.split('/');
  if (parts.length == 2) {
    final num = double.tryParse(parts[0]);
    final den = double.tryParse(parts[1]);
    if (num != null && den != null && den > 0.0 && num > 0.0) {
      return (num / den).round().clamp(1, 240);
    }
    return 0;
  }
  final parsed = double.tryParse(trimmed);
  return (parsed != null && parsed.isFinite && parsed > 0.0)
      ? parsed.round().clamp(1, 240)
      : 0;
}

({bool is10BitLog, HardwareLogSource logSource}) _classifyFfprobeVideoTransfer({
  required String colorTransfer,
  required String pixFmt,
}) {
  final trc = colorTransfer.toLowerCase();
  final fmt = pixFmt.toLowerCase();
  if (trc.contains('apple') && trc.contains('log')) {
    return (is10BitLog: true, logSource: HardwareLogSource.appleLog);
  }
  if (trc.contains('arib-std-b67') ||
      trc.contains('smpte2084') ||
      fmt.contains('10le') ||
      fmt.contains('p010')) {
    return (is10BitLog: true, logSource: HardwareLogSource.hlg10);
  }
  return (is10BitLog: false, logSource: HardwareLogSource.none);
}

/// Extension on [PlatformWebCameraController] providing video recording and native
/// video development capabilities (`S7`, `S7b`).
extension PlatformWebCameraControllerVideoX on PlatformWebCameraController {
  /// Whether the controller is actively recording video.
  bool get isRecordingVideo => _videoRecorder.isRecordingVideo;

  /// Live recording paths and geometry returned by the most recent
  /// [startVideoRecording] call, or `null` when unavailable.
  StartedVideoRecordingInfo? get lastStartedVideoRecording =>
      _videoRecorder.lastStartedVideoRecording;

  /// Inspects a recorded or interrupted fragmented video clip on disk via the
  /// native platform plugin (or local ISO BMFF `'ftyp'` header verification on
  /// non-native desktop I/O hosts), returning `null` on unsupported/driver
  /// hosts or transient inspection errors so callers preserve surviving files.
  Future<RecoveredVideoClipInspection?> inspectVideoClip(String path) async {
    final trimmed = path.trim();
    if (trimmed.isEmpty) {
      return RecoveredVideoClipInspection.invalid();
    }
    if (_driverOverride != null) {
      return null;
    }
    if (!_platform.usesNativeChannel) {
      return _inspectDesktopVideoClipFile(trimmed);
    }
    try {
      final map = await _invokeMap(
        HardwareCameraMethod.inspectVideoClip,
        <String, Object?>{HardwareCameraArg.videoPath: trimmed},
      );
      return decodeRecoveredVideoClipInspection(map);
    } on Object catch (err, st) {
      debugPrint(
        'PlatformWebCameraController: inspectVideoClip($trimmed) failed: $err\n$st',
      );
      return null;
    }
  }

  Future<RecoveredVideoClipInspection?> _inspectDesktopVideoClipFile(
    String path,
  ) async {
    try {
      final file = File(path);
      if (!await file.exists()) {
        return RecoveredVideoClipInspection.invalid();
      }
      final fileLength = await file.length();
      if (fileLength < _mp4HeaderProbeBytes) {
        return RecoveredVideoClipInspection.invalid();
      }
      final raf = await file.open();
      final Uint8List header;
      try {
        header = await raf.read(_mp4HeaderProbeBytes);
      } finally {
        await raf.close();
      }
      if (header.length < _mp4HeaderProbeBytes) {
        return RecoveredVideoClipInspection.invalid();
      }
      for (var i = 0; i < _mp4FtypAsciiTag.length; i++) {
        if (header[_mp4FtypBoxTypeOffset + i] != _mp4FtypAsciiTag[i]) {
          return RecoveredVideoClipInspection.invalid();
        }
      }
      final probed = await _tryProbeDesktopVideoWithFfprobe(path);
      if (probed != null) {
        return probed;
      }
      return RecoveredVideoClipInspection(
        valid: true,
        width: 0,
        height: 0,
        fps: 0,
        durationMs: _desktopRecoveredClipFallbackDurationMs,
        orientationDegrees: 0,
        posterBmpBytes: Uint8List(0),
      );
    } on Object catch (err, st) {
      debugPrint(
        'PlatformWebCameraController: desktop inspectVideoClip($path) failed: $err\n$st',
      );
      return null;
    }
  }

  Future<RecoveredVideoClipInspection?> _tryProbeDesktopVideoWithFfprobe(
    String path,
  ) async {
    try {
      final result = await Process.run(
        'ffprobe',
        <String>[
          '-v',
          'error',
          '-show_entries',
          'format=duration:stream=codec_type,width,height,avg_frame_rate,r_frame_rate,pix_fmt,color_transfer,duration',
          '-of',
          'json',
          path,
        ],
      ).timeout(_desktopFfprobeTimeout);
      if (result.exitCode != 0 || result.stdout is! String) {
        return null;
      }
      final decoded = jsonDecode(result.stdout as String);
      if (decoded is! Map<Object?, Object?>) {
        return null;
      }
      final streams = decoded['streams'];
      if (streams is! List<Object?>) {
        return null;
      }
      Map<Object?, Object?>? videoStream;
      for (final item in streams) {
        if (item is Map<Object?, Object?> && item['codec_type'] == 'video') {
          videoStream = item;
          break;
        }
      }
      if (videoStream == null) {
        return null;
      }
      final width = (videoStream['width'] as num?)?.toInt() ?? 0;
      final height = (videoStream['height'] as num?)?.toInt() ?? 0;
      if (width <= 0 || height <= 0) {
        return null;
      }
      final avgFps =
          _parseFfprobeFrameRate(videoStream['avg_frame_rate'] as String?);
      final fps = avgFps > 0
          ? avgFps
          : _parseFfprobeFrameRate(videoStream['r_frame_rate'] as String?);
      final streamDur = double.tryParse('${videoStream['duration'] ?? ''}');
      final fmtMap = decoded['format'] as Map<Object?, Object?>?;
      final fmtDur = double.tryParse('${fmtMap?['duration'] ?? ''}');
      final durSec = (streamDur != null && streamDur.isFinite && streamDur > 0)
          ? streamDur
          : ((fmtDur != null && fmtDur.isFinite && fmtDur > 0) ? fmtDur : 1.0);
      final durationMs = (durSec * 1000.0).round().clamp(1, 86400000);
      final transfer = _classifyFfprobeVideoTransfer(
        colorTransfer: '${videoStream['color_transfer'] ?? ''}',
        pixFmt: '${videoStream['pix_fmt'] ?? ''}',
      );
      final poster = await _tryExtractDesktopPosterBmp(path);
      return RecoveredVideoClipInspection(
        valid: true,
        width: width,
        height: height,
        fps: fps > 0 ? fps : 30,
        durationMs: durationMs,
        orientationDegrees: 0,
        posterBmpBytes: poster,
        is10BitLog: transfer.is10BitLog,
        logSource: transfer.logSource,
      );
    } on Object catch (err) {
      debugPrint(
        'PlatformWebCameraController: optional ffprobe skipped for $path: $err',
      );
      return null;
    }
  }

  Future<Uint8List> _tryExtractDesktopPosterBmp(String path) async {
    try {
      final result = await Process.run(
        'ffmpeg',
        <String>[
          '-hide_banner',
          '-loglevel',
          'error',
          '-i',
          path,
          '-frames:v',
          '1',
          '-vf',
          'scale=\'if(gte(iw,ih),min($_desktopInspectPosterMaxEdge,iw),-2)\':\'if(gte(iw,ih),-2,min($_desktopInspectPosterMaxEdge,ih))\'',
          '-f',
          'image2pipe',
          '-vcodec',
          'bmp',
          'pipe:1',
        ],
        stdoutEncoding: null,
      ).timeout(_desktopFfprobeTimeout);
      if (result.exitCode == 0 && result.stdout is List<int>) {
        final bytes = Uint8List.fromList(result.stdout as List<int>);
        if (bytes.length > 54 && bytes[0] == 0x42 && bytes[1] == 0x4D) {
          return bytes;
        }
      }
    } on Object catch (err) {
      debugPrint(
        'PlatformWebCameraController: optional ffmpeg poster skipped for $path: $err',
      );
    }
    return Uint8List(0);
  }

  /// Applies the 180-degree shutter-angle rule (`1 / (2 * fps)`) as the default video exposure
  /// duration and enforces 10-bit capability checks when `request.record10BitLog` is true.
  Future<bool> startVideoRecording(VideoRecordingRequest request) async {
    final started = await _videoRecorder.startVideoRecording(
      request: request,
      isStreaming: _streaming,
      capabilities: _capabilities,
      platform: _platform,
      driverOverride: _driverOverride,
    );
    final effectiveLogSource = request.logSource == HardwareLogSource.none
        ? _capabilities.supportedLogSource
        : request.logSource;
    final locksCamera = (_platform == HostCameraPlatform.ios &&
            effectiveLogSource == HardwareLogSource.appleLog) ||
        (_platform == HostCameraPlatform.android &&
            effectiveLogSource == HardwareLogSource.hlg10);
    _recordingLockedCameraClip = started &&
        _driverOverride == null &&
        request.record10BitLog &&
        locksCamera;
    if (_recordingLockedCameraClip) {
      // Untouched hardware 10-bit Log capture (iOS Apple Log / Android HLG10
      // Surface) binds directly to the active camera's sensor stream; refresh
      // native capabilities so UI/routing reflect camera-switch lock.
      await _refreshNativeCapabilities();
    }
    return started;
  }

  /// Re-reads the running camera's capabilities from the native plugin;
  /// failures keep the previous ones.
  Future<void> _refreshNativeCapabilities() async {
    try {
      final raw = await _invokeRaw(
        HardwareCameraMethod.probeCapabilities,
        <String, Object?>{
          HardwareCameraArg.lensFacing: _capabilities.lensFacing.wire,
        },
      ).timeout(PlatformWebCameraController._nativeChannelCallTimeout);
      if (raw is Map<Object?, Object?>) {
        _capabilities = decodeCapabilities(raw);
      }
    } on Object catch (err, st) {
      debugPrint(
        'PlatformWebCameraController: capability refresh failed: $err\n$st',
      );
    }
  }

  /// Records a dropped frame on the active video recording session (`S7`).
  void recordDroppedVideoFrame([int count = 1]) =>
      _videoRecorder.recordDroppedVideoFrame(count);

  /// Clears any stale active video recording state without finalizing a clip.
  void cancelActiveVideoRecording() {
    _recordingLockedCameraClip = false;
    _videoRecorder.cancelActiveRecording();
  }

  /// Stops the active video recording and finalizes the MP4 container and optional `.xmp`
  /// sidecar in the capture cache (`S7` & `S7b`).
  Future<RecordedVideoClip> stopVideoRecording() async {
    try {
      return await _videoRecorder.stopVideoRecording(
        platform: _platform,
        driverOverride: _driverOverride,
      );
    } finally {
      if (_recordingLockedCameraClip) {
        _recordingLockedCameraClip = false;
        await _refreshNativeCapabilities();
      }
    }
  }

  /// Benchmarks candidate `(resolution, fps)` video modes on the current device and returns
  /// sustainable modes (or all modes when `onlySustainable` is false) (`S7`).
  Future<List<VideoModeOption>> benchmarkVideoModes({
    List<VideoModeOption>? candidates,
    bool onlySustainable = true,
  }) =>
      _videoRecorder.benchmarkVideoModes(
        platform: _platform,
        driverOverride: _driverOverride,
        candidates: candidates,
        onlySustainable: onlySustainable,
      );

  /// Develops a recorded 10-bit Log video clip into a new graded SDR MP4 file in the capture
  /// cache while leaving the original Log clip file untouched on disk (`S7b`).
  Future<RecordedVideoClip> developLogVideoClip({
    required RecordedVideoClip sourceClip,
    required String recipeJson,
    String? outputDirectoryPath,
    String? stockId,
  }) =>
      _videoRecorder.developLogVideoClip(
        sourceClip: sourceClip,
        recipeJson: recipeJson,
        platform: _platform,
        driverOverride: _driverOverride,
        outputDirectoryPath: outputDirectoryPath,
        stockId: stockId,
      );

  /// Whether recorded negatives can be developed into graded clips natively.
  ///
  /// Only the AVFoundation (iOS/macOS) and Camera2/MediaCodec (Android)
  /// plugins behind the method channel decode, grade and re-encode real
  /// frames. Linux/Windows have no platform decoder/encoder wired up yet, so
  /// the Darkroom must not offer or auto-start development there; clips keep
  /// their recorded file and the grade stays as metadata.
  bool get supportsVideoDevelop =>
      _driverOverride == null && _platform.usesNativeChannel;

  /// Develops the negative at [sourcePath] into a graded clip at [outputPath] in the
  /// background (decode → Rust film-stock grade → encode, audio passed through).
  /// Completes when the clip is written; poll [videoDevelopProgress] meanwhile.
  Future<DevelopedVideoClip> developVideoClip({
    required String jobId,
    required String sourcePath,
    required String outputPath,
    required String recipeJson,
    required String stockName,
    required HardwareLogSource logSource,
  }) async {
    if (!supportsVideoDevelop) {
      throw const HardwareCaptureUnavailableException(
        'Video development is not available on this platform yet',
      );
    }
    // [supportsVideoDevelop] implies a native method-channel plugin.
    final map = await _invokeMap(
      HardwareCameraMethod.developVideoClip,
      <String, Object?>{
        HardwareCameraArg.developJobId: jobId,
        HardwareCameraArg.sourceClipPath: sourcePath,
        HardwareCameraArg.outputClipPath: outputPath,
        HardwareCameraArg.recipeJson: recipeJson,
        HardwareCameraArg.stockId: stockName,
        HardwareCameraArg.logSource: logSource.wire,
      },
    );
    return decodeDevelopedVideoClip(map);
  }

  /// Fraction of job [jobId] developed so far (`0..1`), or `null` when it is not running.
  Future<double?> videoDevelopProgress(String jobId) async {
    if (!supportsVideoDevelop) {
      return null;
    }
    if (_platform.usesNativeChannel) {
      final map = await _invokeMap(
        HardwareCameraMethod.videoDevelopProgress,
        <String, Object?>{HardwareCameraArg.developJobId: jobId},
      );
      final value = map[HardwareCameraKey.developProgress];
      return value is num && value >= 0 ? value.toDouble() : null;
    }
    return null;
  }

  /// Extracts [frameCount] evenly spaced downscaled BMP scrub frames from the
  /// recorded video at [videoPath] for interactive Film Lab timeline scrubbing.
  Future<List<Uint8List>> extractVideoScrubFrames({
    required String videoPath,
    int frameCount = 9,
    int maxEdge = 480,
  }) async {
    if (!supportsVideoDevelop || videoPath.trim().isEmpty) {
      return const <Uint8List>[];
    }
    final map = await _invokeMap(
      HardwareCameraMethod.extractVideoScrubFrames,
      <String, Object?>{
        HardwareCameraArg.videoPath: videoPath,
        HardwareCameraArg.frameCount: frameCount,
        HardwareCameraArg.maxEdge: maxEdge,
      },
    );
    final raw = map[HardwareCameraKey.scrubFrameBmps];
    if (raw is! List<Object?>) {
      return const <Uint8List>[];
    }
    final out = <Uint8List>[];
    for (final entry in raw) {
      if (entry is Uint8List && entry.isNotEmpty) {
        out.add(entry);
      }
    }
    return List<Uint8List>.unmodifiable(out);
  }

  /// Decodes a single preview frame near [timeMs] from [videoPath] for
  /// interactive Film Lab scrubbing (`exactFrame: false` fast sync frame) and
  /// frame-accurate settle / single-frame stepping (`exactFrame: true`).
  Future<Uint8List?> extractVideoFrameAtMs({
    required String videoPath,
    required int timeMs,
    int maxEdge = 1080,
    bool exactFrame = true,
  }) async {
    if (!supportsVideoDevelop || videoPath.trim().isEmpty) {
      return null;
    }
    final map = await _invokeMap(
      HardwareCameraMethod.extractVideoFrameAtMs,
      <String, Object?>{
        HardwareCameraArg.videoPath: videoPath,
        HardwareCameraArg.timeMs: timeMs,
        HardwareCameraArg.maxEdge: maxEdge,
        HardwareCameraArg.exactFrame: exactFrame,
      },
    );
    final raw = map[HardwareCameraKey.frameBmpBytes];
    return raw is Uint8List && raw.isNotEmpty ? raw : null;
  }

  static const String _videoDevelopStagingPartSuffix = '.part.mp4';

  /// Returns `true` when [path] already exists on disk as a non-empty finished
  /// video output without an active `.part.mp4` staging file beside it.
  Future<bool> hasCompletedVideoFile(String path) async {
    if (path.trim().isEmpty) {
      return false;
    }
    final outputFile = File(path);
    if (!await outputFile.exists()) {
      return false;
    }
    if (await outputFile.length() <= 0) {
      return false;
    }
    return !await File('$path$_videoDevelopStagingPartSuffix').exists();
  }

  /// Deletes a superseded developed clip file that has been superseded; missing files are ignored.
  Future<void> deleteVideoFile(String path) async {
    final file = File(path);
    try {
      await file.delete();
    } on PathNotFoundException {
      // Already absent — nothing to clean up.
    }
  }

  /// Moves the clip file at [path] into [directory] (created on demand) and
  /// returns its new path, or `null` when [path] does not exist (`S7b`: clip
  /// originals must not stay in a purgeable cache).
  Future<String?> relocateVideoFile(String path, String directory) async {
    final file = File(path);
    if (!await file.exists()) {
      return null;
    }
    await Directory(directory).create(recursive: true);
    final target =
        '$directory${Platform.pathSeparator}${file.uri.pathSegments.last}';
    try {
      return (await file.rename(target)).path;
    } on FileSystemException catch (err) {
      // Another volume: copy, then drop the original.
      debugPrint(
        'PlatformWebCameraController: rename of $path failed ($err); copying',
      );
      final copied = await file.copy(target);
      await file.delete();
      return copied.path;
    }
  }

  /// Non-destructively copies an external video clip into [directory] under [targetFileName]
  /// without modifying or removing the user's original source file.
  Future<String?> copyVideoFileToDirectory(
    String sourcePath,
    String directory, {
    required String targetFileName,
  }) async {
    final file = File(sourcePath);
    if (!await file.exists()) {
      return null;
    }
    await Directory(directory).create(recursive: true);
    final target = '$directory${Platform.pathSeparator}$targetFileName';
    return (await file.copy(target)).path;
  }

  /// Writes external video [bytes] into [directory] under [targetFileName].
  Future<String?> writeVideoBytesToDirectory(
    Uint8List bytes,
    String directory, {
    required String targetFileName,
  }) async {
    if (bytes.isEmpty) {
      return null;
    }
    await Directory(directory).create(recursive: true);
    final target = File('$directory${Platform.pathSeparator}$targetFileName');
    await target.writeAsBytes(bytes, flush: true);
    return target.path;
  }

  /// Stops job [jobId]; its pending [developVideoClip] call then fails.
  Future<void> cancelVideoDevelop(String jobId) async {
    if (!supportsVideoDevelop) {
      return;
    }
    if (_platform.usesNativeChannel) {
      await _invokeRaw(
        HardwareCameraMethod.cancelVideoDevelop,
        <String, Object?>{HardwareCameraArg.developJobId: jobId},
      );
    }
  }
}
