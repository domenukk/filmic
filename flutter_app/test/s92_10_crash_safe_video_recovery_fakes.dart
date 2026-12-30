part of 's92_10_crash_safe_video_recovery_test.dart';

final class _VideoRecoveryFakeCameraService extends CrossPlatformCameraService {
  _VideoRecoveryFakeCameraService({required this.videosDir});

  final String videosDir;
  bool streaming = true;
  bool _recording = false;
  bool returnNullFromInspect = false;
  Completer<void>? startVideoRecordingGate;
  StartedVideoRecordingInfo? _lastStarted;
  final Map<String, RecoveredVideoClipInspection> inspectionsByPath =
      <String, RecoveredVideoClipInspection>{};
  final List<String> developCalls = <String>[];
  final List<String> deletedPaths = <String>[];

  @override
  HardwareCameraCapabilities get capabilities =>
      const HardwareCameraCapabilities(
        hasCameraHardware: true,
        supportsRawSensor: true,
        cameraId: _testCameraId,
        activePhysicalCameraId: _testCameraId,
        deviceMake: _testDeviceMake,
        deviceModel: _testDeviceModel,
        cfaPattern: _testCfaPattern,
        sensorWidth: _testSensorWidth,
        sensorHeight: _testSensorHeight,
        lensFacing: CameraLensFacing.back,
        sensorOrientation: SensorMountOrientation.deg90,
        rawResolutionMode: RawResolutionMode.standard,
        supportedLogSource: HardwareLogSource.hlg10,
        supports10BitHdrEncode: true,
      );

  @override
  bool get isLiveCameraStreaming => streaming;

  @override
  bool get isRecordingVideo => _recording;

  @override
  bool get supportsVideoDevelop => true;

  @override
  StartedVideoRecordingInfo? get lastStartedVideoRecording => _lastStarted;

  @override
  LiveStreamState get liveStreamState => LiveStreamState(
    started: streaming,
    previewRenderMode: PreviewRenderMode.engineFrameStream,
  );

  @override
  Future<HardwareCameraCapabilities> probeCapabilities({
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async => capabilities;

  @override
  Future<bool> enableLiveCamera({
    required int width,
    required int height,
    CameraLensFacing lensFacing = CameraLensFacing.back,
  }) async {
    streaming = true;
    return true;
  }

  @override
  Future<bool> startVideoRecording(VideoRecordingRequest request) async {
    final gate = startVideoRecordingGate;
    if (gate != null) {
      await gate.future;
    }
    final outDir = Directory(request.outputDirectory ?? videosDir);
    if (!outDir.existsSync()) {
      outDir.createSync(recursive: true);
    }
    final stem =
        'filmic_video_${_testFixedCaptureUtc.millisecondsSinceEpoch}_${request.record10BitLog ? 'log10' : 'sdr'}';
    final videoPath = joinStoragePath(outDir.path, '$stem.mp4');
    final xmpPath = joinStoragePath(outDir.path, '$stem.xmp');
    File(videoPath).writeAsBytesSync(_testMp4SentinelBytes, flush: true);
    File(xmpPath).writeAsStringSync('<x:xmpmeta/>', flush: true);
    _recording = true;
    _lastStarted = StartedVideoRecordingInfo(
      videoFilePath: videoPath,
      xmpSidecarPath: xmpPath,
      width: request.width,
      height: request.height,
      fps: request.fpsValue,
      orientationDegrees: request.orientationDegrees,
      is10BitLog: request.record10BitLog,
      logSource: request.logSource,
    );
    return true;
  }

  @override
  Future<RecordedVideoClip> stopVideoRecording() async {
    _recording = false;
    final info = _lastStarted!;
    return RecordedVideoClip(
      videoFilePath: info.videoFilePath,
      xmpSidecarPath: info.xmpSidecarPath,
      posterBmpBytes: encodeSolidPosterBmp(),
      width: info.width,
      height: info.height,
      fps: info.fps,
      durationMs: _testRecoveredDurationMs,
      droppedFrames: 0,
      orientationDegrees: info.orientationDegrees,
      is10BitLog: info.is10BitLog,
      logSource: info.logSource,
    );
  }

  @override
  Future<RecoveredVideoClipInspection?> inspectVideoClip(String path) async {
    if (returnNullFromInspect) {
      return null;
    }
    final normalized = path.replaceAll(r'\', '/');
    for (final entry in inspectionsByPath.entries) {
      if (entry.key.replaceAll(r'\', '/') == normalized) {
        return entry.value;
      }
    }
    final file = File(path);
    if (!file.existsSync() || file.lengthSync() <= 0) {
      return RecoveredVideoClipInspection.invalid();
    }
    return RecoveredVideoClipInspection.invalid();
  }

  @override
  Future<bool> hasCompletedVideoFile(String path) async {
    final file = File(path);
    return file.existsSync() &&
        file.lengthSync() > 0 &&
        !File('$path.part.mp4').existsSync();
  }

  @override
  Future<void> deleteVideoFile(String path) async {
    deletedPaths.add(path);
    final file = File(path);
    if (file.existsSync()) {
      file.deleteSync();
    }
  }

  @override
  Future<DevelopedVideoClip> developVideoClip({
    required String jobId,
    required String sourcePath,
    required String outputPath,
    required String recipeJson,
    required String stockName,
    required HardwareLogSource logSource,
  }) async {
    developCalls.add(jobId);
    final outFile = File(outputPath);
    outFile.parent.createSync(recursive: true);
    outFile.writeAsBytesSync(_testMp4SentinelBytes, flush: true);
    return DevelopedVideoClip(
      videoFilePath: outputPath,
      frames: _testDevelopedFrames,
      elapsed: const Duration(milliseconds: _testDevelopElapsedMs),
      posterBmpBytes: encodeSolidPosterBmp(),
    );
  }
}

final class _SpyVideoLibraryService extends SystemPhotoLibraryService {
  _SpyVideoLibraryService({required String exportsDir})
    : super(picturesDirOverride: exportsDir);

  final List<({String basename, String? videoPath, String? replaceUri})>
  savedVideos = <({String basename, String? videoPath, String? replaceUri})>[];
  int _nextId = 100;

  @override
  Future<SystemLibrarySaveResult> saveVideo({
    String? basename,
    String? stem,
    String? videoPath,
    Uint8List? videoBytes,
    String mimeType = 'video/mp4',
  }) async {
    final effectiveStem = basename ?? stem ?? 'FMC_VIDEO';
    savedVideos.add((
      basename: effectiveStem,
      videoPath: videoPath,
      replaceUri: activeSaveReplaceVideoUri,
    ));
    final uri =
        activeSaveReplaceVideoUri ??
        '$_testMediaStoreVideoUriPrefix${_nextId++}';
    return SystemLibrarySaveResult(
      saved: true,
      basename: effectiveStem,
      destinationFolder: _testMediaStoreFolder,
      savedVideoLocation: uri,
    );
  }

  @override
  Future<({int deletedCount, bool hadUnresolvedNativeUris})>
  deleteExportedCaptureDetailed({
    required String basename,
    List<String> savedUris = const <String>[],
    String? protectedDirectoryPrefix,
  }) async => (deletedCount: savedUris.length, hadUnresolvedNativeUris: false);
}
