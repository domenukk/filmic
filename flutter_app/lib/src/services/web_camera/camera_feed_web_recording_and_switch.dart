part of '../camera_feed_web.dart';

/// Camera switching, video recording, still capture, and stream teardown
/// for [PlatformWebCameraController].
extension PlatformWebCameraRecordingAndSwitchX on PlatformWebCameraController {
  /// Selects a physical camera on web by reopening the stream with
  /// `getUserMedia({deviceId: {exact}})` (`S3`).
  Future<bool> selectPhysicalCamera(String cameraId) async {
    if (_driverOverride != null) return true;
    if (!_streaming) return false;
    if (_refuseSwitchWhileRecording()) return false;
    return _reopenOnDevice(cameraId, lensFacing: _capabilities.lensFacing);
  }

  /// Reopening `getUserMedia` on another device ends the tracks feeding the
  /// active `MediaRecorder`, which would silently truncate the clip, so camera
  /// switches are refused while a recording is in flight (mirrors the IO
  /// controller's guard).
  bool _refuseSwitchWhileRecording() {
    if (!isRecordingVideo) return false;
    debugPrint(
      '[PlatformWebCameraController] cannot switch camera while recording video',
    );
    return true;
  }

  /// Reopens the live stream on [deviceId] and confirms the browser actually
  /// delivered that device; otherwise restores the previous camera.
  Future<bool> _reopenOnDevice(
    String deviceId, {
    required CameraLensFacing lensFacing,
  }) async {
    final realDeviceId = deviceId.split('#').first;
    final previousCaps = _capabilities;
    if (_streaming && previousCaps.cameraId == realDeviceId) return true;
    final (targetWidth, targetHeight) = (
      _effectiveStreamWidth,
      _effectiveStreamHeight,
    );
    final opened = await _openBrowserStream(
      WebCameraByDeviceId(realDeviceId),
      targetWidth: targetWidth,
      targetHeight: targetHeight,
      lensFacing: lensFacing,
    );
    if (opened && _capabilities.cameraId == realDeviceId) return true;
    debugPrint(
      '[PlatformWebCameraController] Camera $deviceId did not open '
      '(got ${_capabilities.cameraId}); restoring ${previousCaps.cameraId}',
    );
    final prevId = previousCaps.cameraId;
    if (previousCaps.hasCameraHardware && prevId != null) {
      final selector = prevId == PlatformWebCameraController._defaultWebCameraId
          ? WebCameraByFacing(previousCaps.lensFacing)
          : WebCameraByDeviceId(prevId);
      final restored = await _openBrowserStream(
        selector,
        targetWidth: targetWidth,
        targetHeight: targetHeight,
        lensFacing: previousCaps.lensFacing,
      );
      if (!restored) {
        debugPrint(
          '[PlatformWebCameraController] Failed to restore camera $prevId',
        );
      }
    }
    return false;
  }

  /// Starts browser `MediaRecorder` video recording (`S7` & `S7b`).
  Future<bool> startVideoRecording(VideoRecordingRequest request) async {
    if (!_streaming) {
      throw const HardwareCaptureUnavailableException(
        WebCameraConstraintConstants.cameraNotRunningReason,
      );
    }
    if (!request.flashMode.isContinuousTorch) {
      _disarmWebAfAssistPulse();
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

    final lockedExposureNs = request.lockedExposureTimeNs;
    _lastAppliedVideoExposureTimeNs = lockedExposureNs ?? 0;
    if (lockedExposureNs != null) {
      await _constraintsService.setManualExposure(
        _activeVideoTrack(),
        exposureTimeNs: lockedExposureNs,
        iso: PlatformWebCameraController._defaultVideoRecordingIso,
      );
    } else if (isAutoExposure && _boundedAeTracker.limits.isActive) {
      await _applyWebAutoExposureLimits(_activeVideoTrack());
    }

    final liveVideo = _videoElement;
    final directBmp = liveVideo != null
        ? WebVideoMediaService.captureImmediateElementBmp(liveVideo)
        : Uint8List(0);
    final frame = directBmp.isEmpty ? grabCurrentRgbFrame() : null;
    final initialPosterBmp = directBmp.isNotEmpty
        ? directBmp
        : (frame != null
              ? encodeRgb8ToBmp(
                  rgbBytes: frame.rgbBytes,
                  width: frame.width,
                  height: frame.height,
                )
              : encodeSolidPosterBmp());

    final recordingStream = await _buildRecordingMediaStream(request);
    try {
      return _videoRecorderService.startRecording(
        request: request,
        mediaStream: recordingStream,
        initialPosterBmp: initialPosterBmp,
      );
    } on Object {
      _stopAuxiliaryRecordingStreams();
      rethrow;
    }
  }

  Future<web.MediaStream?> _buildRecordingMediaStream(
    VideoRecordingRequest request,
  ) async {
    _stopAuxiliaryRecordingStreams();
    // When full browser video development is available, record the untouched
    // camera negative so background develop and Film Lab re-edits never
    // double-grade (matching Android/iOS). Fall back to the live graded WebGPU
    // canvas stream otherwise.
    final gradedCanvasStream = (supportsVideoDevelop && _mediaStream != null)
        ? null
        : _gpuViewfinder.captureCanvasStream(fps: request.fpsValue);
    _recordingCanvasStream = gradedCanvasStream;
    final videoSource = gradedCanvasStream ?? _mediaStream;
    if (videoSource == null) {
      return null;
    }
    web.MediaStream? audioStream;
    if (request.enableAudio &&
        PlatformWebCameraController._isBrowserMediaSupported) {
      try {
        final JSAny audioConstraint =
            request.audioInputMode == ProAudioInputMode.unprocessed
            ? web.MediaTrackConstraints(
                echoCancellation: false.toJS,
                noiseSuppression: false.toJS,
                autoGainControl: false.toJS,
              )
            : true.toJS;
        audioStream = await web.window.navigator.mediaDevices
            .getUserMedia(
              web.MediaStreamConstraints(
                video: false.toJS,
                audio: audioConstraint,
              ),
            )
            .toDart;
        _recordingAudioStream = audioStream;
      } on Object catch (err, stackTrace) {
        debugPrint(
          '[PlatformWebCameraController] Web microphone capture unavailable, recording silent clip: $err\n$stackTrace',
        );
      }
    }
    if (audioStream == null && gradedCanvasStream == null) {
      return _mediaStream;
    }
    final combined = web.MediaStream();
    for (final track in videoSource.getVideoTracks().toDart) {
      combined.addTrack(track);
    }
    if (audioStream != null) {
      for (final track in audioStream.getAudioTracks().toDart) {
        combined.addTrack(track);
      }
    }
    return combined;
  }

  void _stopAuxiliaryRecordingStreams() {
    final audio = _recordingAudioStream;
    _recordingAudioStream = null;
    if (audio != null) {
      for (final track in audio.getTracks().toDart) {
        track.stop();
      }
    }
    final canvasStream = _recordingCanvasStream;
    _recordingCanvasStream = null;
    if (canvasStream != null) {
      for (final track in canvasStream.getTracks().toDart) {
        track.stop();
      }
    }
  }

  /// Records a dropped frame on the active web video recording session (`S7`).
  void recordDroppedVideoFrame([int count = 1]) =>
      _videoRecorderService.recordDroppedFrame(count);

  /// Clears any stale active video recording state without finalizing a clip.
  void cancelActiveVideoRecording() {
    _videoRecorderService.cancelActiveRecording();
  }

  /// Stops `MediaRecorder` recording, creates a playable `blob:` URL, and restores continuous AE (`S7`).
  Future<RecordedVideoClip> stopVideoRecording() async {
    final video = _videoElement;
    try {
      return await _videoRecorderService.stopRecording(
        fallbackWidth: (video != null && video.videoWidth > 0)
            ? video.videoWidth
            : _width,
        fallbackHeight: (video != null && video.videoHeight > 0)
            ? video.videoHeight
            : _height,
      );
    } finally {
      _stopAuxiliaryRecordingStreams();
      final track = _activeVideoTrack();
      if (isAutoExposure && track != null) {
        if (_boundedAeTracker.limits.isActive) {
          await _applyWebAutoExposureLimits(track);
        } else {
          await _restoreContinuousWebExposure(track);
        }
      }
    }
  }

  /// Benchmarks candidate `(resolution, fps)` modes on web (`S7`).
  Future<List<VideoModeOption>> benchmarkVideoModes({
    List<VideoModeOption>? candidates,
    bool onlySustainable = true,
  }) => _videoRecorderService.benchmarkVideoModes(
    candidates: candidates,
    onlySustainable: onlySustainable,
  );

  /// Whether browser offscreen video development (shared Rust WASM keyframed
  /// film-stock grading + `tonband` audio time-stretching + `MediaRecorder`)
  /// is ready in the current runtime.
  bool get supportsVideoDevelop =>
      _driverOverride == null && _videoMediaService.isSupported;

  /// Reopening `getUserMedia` would end the `MediaRecorder` stream.
  bool get supportsCameraSwitchWhileRecording => false;

  /// Not available on web: stills come from the same `<video>` stream.
  bool get supportsStillCaptureWhileRecording => false;

  /// Web MediaRecorder errors directly on denied audio; never silently muted.
  bool get lastRecordingAudioPermissionDenied => false;

  /// Browser MediaRecorder clips live in memory until finalized; no disk WAL path.
  StartedVideoRecordingInfo? get lastStartedVideoRecording => null;

  /// Inspects a browser `blob:` / `http(s):` video URL for dimensions, finite
  /// duration, BMP poster thumbnail, and ISO BMFF `HLG10`/`Apple Log` tags.
  Future<RecoveredVideoClipInspection?> inspectVideoClip(String path) =>
      _videoMediaService.inspectVideoClip(path);

  /// Develops a browser video clip non-destructively (trim, keyframed film-stock
  /// grade, bilinear reframe, and `tonband` pitch-preserving audio time-stretch).
  Future<DevelopedVideoClip> developVideoClip({
    required String jobId,
    required String sourcePath,
    required String outputPath,
    required String recipeJson,
    required String stockName,
    required HardwareLogSource logSource,
  }) {
    if (!supportsVideoDevelop) {
      return Future<DevelopedVideoClip>.error(
        const HardwareCaptureUnavailableException(
          'Browser video development requires MediaRecorder and initialized WASM video bindings',
        ),
      );
    }
    return _videoMediaService.developVideoClip(
      jobId: jobId,
      sourcePath: sourcePath,
      recipeJson: recipeJson,
      stockName: stockName,
      logSource: logSource,
      onTrackBlobUrl: _videoRecorderService.trackBlobUrl,
    );
  }

  /// Reports active browser video development progress in `[0.0, 1.0]`.
  Future<double?> videoDevelopProgress(String jobId) =>
      Future<double?>.value(_videoMediaService.progressForJob(jobId));

  /// Extracts evenly spaced BMP scrub thumbnails from a browser video URL.
  Future<List<Uint8List>> extractVideoScrubFrames({
    required String videoPath,
    int frameCount = 16,
    int maxEdge = 720,
  }) => _videoMediaService.extractVideoScrubFrames(
    videoUrl: videoPath,
    frameCount: frameCount,
    maxEdge: maxEdge,
  );

  /// Extracts a single BMP preview frame at [timeMs] from a browser video URL.
  Future<Uint8List?> extractVideoFrameAtMs({
    required String videoPath,
    required int timeMs,
    int maxEdge = 1080,
    bool exactFrame = true,
  }) => _videoMediaService.extractVideoFrameAtMs(
    videoUrl: videoPath,
    timeMs: timeMs,
    maxEdge: maxEdge,
  );

  /// Browser clips live in memory/IndexedDB rather than local filesystem files.
  Future<bool> hasCompletedVideoFile(String path) => Future<bool>.value(false);

  /// Revokes a superseded `blob:` video URL on web.
  Future<void> deleteVideoFile(String path) {
    _videoRecorderService.revokeUrl(path);
    return Future<void>.value();
  }

  /// Browser clips live in memory/IndexedDB: nothing to relocate.
  Future<String?> relocateVideoFile(String path, String directory) =>
      Future<String?>.value();

  /// Tracks a zero-copy browser `blob:` URL produced by drag-and-drop import so
  /// [deleteVideoFile] and teardown revoke it cleanly without RAM duplication.
  Future<String?> copyVideoFileToDirectory(
    String sourcePath,
    String directory, {
    required String targetFileName,
  }) {
    final trimmed = sourcePath.trim();
    if (!trimmed.startsWith('blob:')) {
      return Future<String?>.value();
    }
    _videoRecorderService.trackBlobUrl(trimmed);
    return Future<String?>.value(trimmed);
  }

  /// Exposes imported external video [bytes] as a tracked browser `blob:` URL.
  Future<String?> writeVideoBytesToDirectory(
    Uint8List bytes,
    String directory, {
    required String targetFileName,
  }) async {
    if (bytes.isEmpty) {
      return null;
    }
    final mime = mimeTypeForVideoFileName(targetFileName);
    final blob = web.Blob(
      <JSAny>[bytes.toJS].toJS,
      web.BlobPropertyBag(type: mime),
    );
    final url = web.URL.createObjectURL(blob);
    _videoRecorderService.trackBlobUrl(url);
    return url;
  }

  /// Cancels an active browser video development job.
  Future<void> cancelVideoDevelop(String jobId) {
    _videoMediaService.cancelJob(jobId);
    return Future<void>.value();
  }

  /// Develops a 10-bit Log clip into a new graded SDR clip on web (`S7b`).
  Future<RecordedVideoClip> developLogVideoClip({
    required RecordedVideoClip sourceClip,
    required String recipeJson,
    String? outputDirectoryPath,
    String? stockId,
  }) async {
    if (!sourceClip.is10BitLog ||
        sourceClip.logSource == HardwareLogSource.none) {
      throw StateError(
        'S7b: Source video clip is not a 10-bit Log recording '
        '(is10BitLog=${sourceClip.is10BitLog}, logSource=${sourceClip.logSource.wire})',
      );
    }
    if (supportsVideoDevelop && sourceClip.videoFilePath.startsWith('blob:')) {
      final jobId = 'log-${DateTime.now().microsecondsSinceEpoch}';
      final result = await _videoMediaService.developVideoClipDetailed(
        jobId: jobId,
        sourcePath: sourceClip.videoFilePath,
        recipeJson: recipeJson,
        stockName: stockId ?? '',
        logSource: sourceClip.logSource,
        onTrackBlobUrl: _videoRecorderService.trackBlobUrl,
      );
      return RecordedVideoClip(
        videoFilePath: result.clip.videoFilePath,
        posterBmpBytes: result.clip.posterBmpBytes ?? sourceClip.posterBmpBytes,
        width: result.width,
        height: result.height,
        fps: result.fps,
        durationMs: result.durationMs,
        droppedFrames: sourceClip.droppedFrames,
        orientationDegrees: sourceClip.orientationDegrees,
        is10BitLog: false,
        logSource: HardwareLogSource.none,
      );
    }
    return _videoRecorderService.developLogVideoClip(
      sourceClip: sourceClip,
      recipeJson: recipeJson,
      outputDirectoryPath: outputDirectoryPath,
    );
  }

  void stopVideoStream() {
    _afAssistPulseTimer?.cancel();
    _afAssistPulseTimer = null;
    _stopAuxiliaryRecordingStreams();
    _gpuViewfinder.detach();
    final override = _driverOverride;
    if (override != null) {
      _streaming = false;
      override.stopLiveStream();
      return;
    }
    if (_videoRecorderService.isRecording) {
      _videoRecorderService.cancelActiveRecording();
    }
    _stopActiveStreams(_mediaStream);
    PlatformWebCameraController._teardownVideoElement(_videoElement);
    _mediaStream = null;
    _videoElement = null;
    _canvasElement = null;
    _ctx2d = null;
    _qrScanCanvas = null;
    _qrScanCtx = null;
    _maxPhotoSize = null;
    _streaming = false;
    _liveStreamState = PlatformWebCameraController._stoppedWebgpuStreamState;
    _width = 0;
    _height = 0;
    _manualExposureActive = false;
    _aeAfExplicitlyLocked = false;
    _manualWhiteBalanceLocked = false;
    _halfPressTransientLock = false;
    _pinnedTapFocusPoint = null;
    _boundedAeTracker.resetTrackState();
  }

  Future<bool> switchCamera() async {
    if (_refuseSwitchWhileRecording()) return false;
    final nextFacing = _capabilities.lensFacing == CameraLensFacing.front
        ? CameraLensFacing.back
        : CameraLensFacing.front;
    final override = _driverOverride;
    if (override != null) {
      final previousCaps = _capabilities;
      final nextCaps = await override.probeCapabilities(lensFacing: nextFacing);
      if (!nextCaps.hasCameraHardware ||
          (nextCaps.lensFacing != nextFacing &&
              nextCaps.cameraId == previousCaps.cameraId)) {
        return false;
      }
      final started = await startVideoStream(
        targetWidth: _effectiveStreamWidth,
        targetHeight: _effectiveStreamHeight,
        lensFacing: nextFacing,
      );
      if (!started) _capabilities = previousCaps;
      return started;
    }
    if (!_streaming ||
        !_capabilities.hasCameraHardware ||
        !PlatformWebCameraController._isBrowserMediaSupported) {
      return false;
    }
    final String nextDeviceId;
    try {
      final devices = await web.window.navigator.mediaDevices
          .enumerateDevices()
          .toDart;
      final curId = _capabilities.cameraId;
      final videoDevs = devices.toDart
          .where(
            (d) =>
                d.kind == PlatformWebCameraController._videoInputKind &&
                d.deviceId.isNotEmpty,
          )
          .toList(growable: false);
      if (videoDevs.every((d) => d.deviceId == curId)) {
        _capabilities = _capabilities.copyWith(lensFacing: nextFacing);
        return true;
      }
      final idx = videoDevs.indexWhere((d) => d.deviceId == curId);
      nextDeviceId =
          videoDevs[idx < 0 ? 0 : (idx + 1) % videoDevs.length].deviceId;
    } on Object catch (err, st) {
      debugPrint(
        '[PlatformWebCameraController] enumerateDevices error: $err\n$st',
      );
      return false;
    }
    return _reopenOnDevice(nextDeviceId, lensFacing: nextFacing);
  }

  web.MediaStreamTrack? _activeVideoTrack() {
    final tracks = _mediaStream?.getVideoTracks().toDart;
    return (tracks == null || tracks.isEmpty) ? null : tracks.first;
  }
}
