part of 'filmic_controller.dart';

/// S7 Video Capture & S7b 10-Bit Log Video controller actions:
/// - Switching between `CaptureMode.photo` and `CaptureMode.video` (with 180° shutter default `1/60` for 30fps)
/// - Hardware capability gating for 10-bit Log (`canEnableLogRecording`)
/// - 10-bit Log recording toggle and one-tap `'FLAT'` monitoring view toggle
/// - Recording state machine (`RecordingIdle -> RecordingArming -> RecordingActive -> RecordingFinalizing -> RecordingSaved`)
/// - Unified Darkroom roll (`PhotoRollItem` + `VideoRollItem`), inline playback, and non-destructive Log clip development
extension FilmicStudioControllerVideoX on FilmicStudioController {
  /// Default cinema frame rate (fps) when entering `CaptureMode.video` (`S7`).
  static const int defaultCinemaFps = 30;

  /// Default 180-degree shutter speed (`1 / (2 * 30)` = `1/60 s`) when entering `CaptureMode.video` (`S7`).
  static const double defaultVideo180ShutterSpeedS =
      1.0 / (2 * defaultCinemaFps);

  /// Switches between `CaptureMode.photo` and `CaptureMode.video` (or any [CaptureMode]) (`S7`).
  ///
  /// When switching to [CaptureMode.video], defaults manual shutter speed to the 180° rule
  /// (`1 / (2 * fps)` = `1/60` for 30fps).
  void setCaptureMode(CaptureMode mode) {
    if (mode == CaptureMode.video) {
      _setState(
        _currentState.copyWith(
          captureMode: CaptureMode.video,
          shutterSpeedS: defaultVideo180ShutterSpeedS,
        ),
      );
      unawaited(
        setManualSensorExposure(
          shutterSpeedSeconds: defaultVideo180ShutterSpeedS,
        ),
      );
      return;
    }
    _setState(
      _currentState.copyWith(
        captureMode: mode,
        recordingState: const RecordingIdle(),
      ),
    );
  }

  /// Updates `canEnableLogRecording` based on whether the active camera supports real linear/10-bit Log (`S7b`).
  ///
  /// When `available` is `false`, forces `logRecordingEnabled = false` and `logFlatViewEnabled = false`
  /// so Log is never offered or enabled on 8-bit ISP cameras.
  void setLogRecordingCapability({
    required bool available,
    String logSourceLabel = 'ACEScct',
  }) {
    _setState(
      _currentState.copyWith(
        canEnableLogRecording: available,
        logSourceLabel: logSourceLabel,
        logRecordingEnabled:
            available ? _currentState.logRecordingEnabled : false,
        logFlatViewEnabled:
            available ? _currentState.logFlatViewEnabled : false,
      ),
    );
  }

  /// Toggles 10-bit Log video recording when [FilmicStudioState.canEnableLogRecording] is `true` (`S7b`).
  void toggleLogRecording() {
    if (!_currentState.canEnableLogRecording) {
      _setState(
        _currentState.copyWith(
          logRecordingEnabled: false,
          logFlatViewEnabled: false,
        ),
      );
      return;
    }
    final nextEnabled = !_currentState.logRecordingEnabled;
    final nextRecipe = _bridge.syncActiveRecipe(
      _currentState.activeRecipe.copyWith(
        logMode: nextEnabled
            ? SensorLogMode.acesCct.id
            : SensorLogMode.linearScene.id,
      ),
    );
    final nextCurves = _bridge.evaluateToneCurves(nextRecipe);
    _setState(
      _currentState.copyWith(
        logRecordingEnabled: nextEnabled,
        logFlatViewEnabled:
            nextEnabled ? _currentState.logFlatViewEnabled : false,
        activeRecipe: nextRecipe,
        toneCurveSamples: nextCurves,
      ),
    );
    _refreshViewfinder();
  }

  /// Toggles the one-tap `'FLAT'` ungraded Log view while monitoring a 10-bit Log signal (`S7b`).
  void toggleLogFlatView() {
    if (!_currentState.canEnableLogRecording ||
        !_currentState.logRecordingEnabled) {
      return;
    }
    _setState(
      _currentState.copyWith(
        logFlatViewEnabled: !_currentState.logFlatViewEnabled,
      ),
    );
    _refreshViewfinder();
  }

  /// Starts or stops video recording depending on the current [RecordingState] (`S7`).
  Future<void> toggleVideoCapture() {
    if (_currentState.recordingState is RecordingActive ||
        _currentState.recordingState is RecordingArming) {
      return stopVideoCapture();
    }
    return startVideoCapture();
  }

  /// Starts an `S7` / `S7b` video recording session:
  /// transitions `RecordingIdle -> RecordingArming -> RecordingActive(Duration.zero, 0)`.
  Future<void> startVideoCapture({
    int width = 1920,
    int height = 1080,
    int fps = defaultCinemaFps,
  }) async {
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.shutterThump));
    final shutter180 = 1.0 / (2 * (fps < 1 ? defaultCinemaFps : fps));
    _setState(
      _currentState.copyWith(
        captureMode: CaptureMode.video,
        shutterSpeedS: shutter180,
        recordingState: const RecordingArming(),
      ),
    );

    final recordLog =
        _currentState.canEnableLogRecording && _currentState.logRecordingEnabled;
    if (_currentState.feedSourceMode == CameraFeedSourceMode.webOrDeviceCamera &&
        _cameraService.isLiveCameraStreaming) {
      try {
        await _cameraService.startVideoRecording(
          VideoRecordingRequest(
            resolution: VideoResolutionPreset.fromDimensions(width, height),
            fps: VideoFrameRate.fromFps(fps),
            orientationDegrees: _currentState.captureOrientation.degrees,
            record10BitLog: recordLog,
            logSource: recordLog
                ? (_currentState.hardwareCapabilities.supportedLogSource !=
                        HardwareLogSource.none
                    ? _currentState.hardwareCapabilities.supportedLogSource
                    : HardwareLogSource.filmicLogFromRaw)
                : HardwareLogSource.none,
            recipeJson: _bridge.toJson(_currentState.activeRecipe),
          ),
        );
      } on Object catch (err) {
        _setState(
          _currentState.copyWith(
            recordingState: RecordingFailed(reason: err.toString()),
          ),
        );
        return;
      }
    }

    _setState(
      _currentState.copyWith(
        recordingState: const RecordingActive(
          elapsed: Duration.zero,
          droppedFrames: 0,
        ),
      ),
    );
  }

  /// Advances the active recording timer and dropped-frame counter (`S7`).
  void advanceRecordingElapsed(
    Duration elapsed, {
    int droppedFrames = 0,
  }) {
    _setState(
      _currentState.copyWith(
        recordingState: RecordingActive(
          elapsed: elapsed,
          droppedFrames: droppedFrames,
        ),
      ),
    );
  }

  /// Stops the active video recording session (`S7` & `S7b`):
  /// transitions `RecordingActive -> RecordingFinalizing -> RecordingSaved(clipId)`,
  /// appends a [VideoRollItem] to [FilmicStudioState.capturedVideoClips], and saves to [SystemPhotoLibraryService].
  Future<void> stopVideoCapture() async {
    final currentRec = _currentState.recordingState;
    var recordedDuration = const Duration(seconds: 12);
    var recordedDroppedFrames = 0;
    if (currentRec is RecordingActive) {
      if (currentRec.elapsed > Duration.zero) {
        recordedDuration = currentRec.elapsed;
      }
      recordedDroppedFrames = currentRec.droppedFrames;
    }

    _setState(
      _currentState.copyWith(
        recordingState: const RecordingFinalizing(),
      ),
    );

    final clipNumber = _captureCounter;
    _captureCounter += 1;
    final clipId = 'VID-${clipNumber.toString().padLeft(4, '0')}';
    final recordLog =
        _currentState.canEnableLogRecording && _currentState.logRecordingEnabled;

    final rollDir = ref.read(storageLocationsProvider).rollDir;
    var width = 1920;
    var height = 1080;
    var fps = defaultCinemaFps;
    var videoFilePath = '$rollDir/$clipId.mp4';
    String? xmpSidecarPath = recordLog ? '$rollDir/$clipId.xmp' : null;
    Uint8List posterBmpBytes;

    if (_cameraService.isRecordingVideo) {
      try {
        final hwClip = await _cameraService.stopVideoRecording();
        width = hwClip.width;
        height = hwClip.height;
        fps = hwClip.fps;
        videoFilePath = hwClip.videoFilePath;
        xmpSidecarPath = hwClip.xmpSidecarPath ?? xmpSidecarPath;
        if (hwClip.durationMs > 0 &&
            recordedDuration == const Duration(seconds: 12)) {
          recordedDuration = Duration(milliseconds: hwClip.durationMs);
        }
        if (hwClip.droppedFrames > recordedDroppedFrames) {
          recordedDroppedFrames = hwClip.droppedFrames;
        }
        posterBmpBytes = hwClip.posterBmpBytes;
      } on Object catch (err) {
        _setState(
          _currentState.copyWith(
            recordingState: RecordingFailed(reason: err.toString()),
          ),
        );
        return;
      }
    } else {
      final liveBmp = _currentState.liveFrame?.gradedBmpBytes;
      if (liveBmp != null && liveBmp.isNotEmpty) {
        posterBmpBytes = liveBmp;
      } else {
        final sim = _bridge.renderSimulatedViewfinderFrame(
          scene: _currentState.scenePreset,
          width: AppConstants.viewfinderDefaultWidth,
          height: AppConstants.viewfinderDefaultHeight,
          recipe: _currentState.activeRecipe,
          stockId: _currentState.activeStockId,
          iso: _currentState.activeRecipe.iso,
          shutterSpeedS: _currentState.shutterSpeedS,
          focusDistanceM: _currentState.focusDistanceM,
          timeSec: _currentState.simulationTimeSec,
          useBayerRawPipeline: false,
        );
        posterBmpBytes = sim.gradedBmpBytes;
      }
    }

    final item = VideoRollItem(
      id: clipId,
      capturedAt: DateTime.now().toUtc(),
      videoFilePath: videoFilePath,
      xmpSidecarPath: xmpSidecarPath,
      posterBmpBytes: posterBmpBytes,
      width: width,
      height: height,
      fps: fps,
      duration: recordedDuration,
      droppedFrames: recordedDroppedFrames,
      is10BitLog: recordLog,
      logSourceLabel: _currentState.logSourceLabel,
      stockId: _currentState.activeStockId,
      recipeSnapshot: _currentState.activeRecipe,
    );

    final updatedClips = <VideoRollItem>[
      item,
      ..._currentState.capturedVideoClips,
    ];
    _setState(
      _currentState.copyWith(
        capturedVideoClips: updatedClips,
        selectedVideoClipId: clipId,
        recordingState: RecordingSaved(clipId: clipId),
      ),
    );

    unawaited(
      SystemPhotoLibraryService()
          .saveCapture(
            basename: clipId,
            jpegBytes: posterBmpBytes,
          )
          .then<void>(
            (_) {},
            onError: (Object err, StackTrace _) {
              debugPrint(
                'FilmicStudioController: system library save for video clip $clipId skipped: $err',
              );
            },
          ),
    );
  }

  /// Selects a [VideoRollItem] by ID in the Darkroom (`S7`).
  void selectVideoClip(String clipId) {
    _setState(_currentState.copyWith(selectedVideoClipId: clipId));
  }

  /// Toggles inline playback of a [VideoRollItem] in the Darkroom (`S7`).
  void toggleVideoClipInlinePlayback(String clipId) {
    final updated = <VideoRollItem>[
      for (final clip in _currentState.capturedVideoClips)
        if (clip.id == clipId)
          clip.copyWith(isPlayingInline: !clip.isPlayingInline)
        else if (clip.isPlayingInline)
          clip.copyWith(isPlayingInline: false)
        else
          clip,
    ];
    _setState(
      _currentState.copyWith(
        capturedVideoClips: updated,
        selectedVideoClipId: clipId,
      ),
    );
  }

  /// Non-destructively develops the selected 10-bit Log [VideoRollItem] into a new graded SDR
  /// [VideoRollItem] using the active (or [targetStockId]) film stock & recipe, leaving the
  /// original 10-bit Log clip and its file 100% untouched (`S7b`).
  Future<VideoRollItem?> developSelectedLogVideoClip({
    FilmStockId? targetStockId,
  }) async {
    VideoRollItem? sourceClip = _currentState.selectedVideoClip;
    if (sourceClip == null || !sourceClip.is10BitLog) {
      for (final candidate in _currentState.capturedVideoClips) {
        if (candidate.is10BitLog) {
          sourceClip = candidate;
          break;
        }
      }
    }
    if (sourceClip == null || !sourceClip.is10BitLog) {
      return null;
    }

    final effectiveStockId = targetStockId ?? _currentState.activeStockId;
    final effectiveRecipe = targetStockId != null
        ? _bridge.syncActiveRecipe(_bridge.presetForStock(targetStockId).recipe)
        : _currentState.activeRecipe;

    final resolvedLogSource =
        _resolveHardwareLogSource(sourceClip.logSourceLabel);
    Uint8List gradedPoster = sourceClip.posterBmpBytes;
    try {
      final decoded = decodeBmpTo10BitLogFrame(sourceClip.posterBmpBytes);
      final Uint16List frame10Bit;
      final int frameWidth;
      final int frameHeight;
      if (decoded != null) {
        frame10Bit = decoded.logFrame10Bit;
        frameWidth = decoded.width;
        frameHeight = decoded.height;
      } else {
        frameWidth = AppConstants.videoPosterDefaultWidth;
        frameHeight = AppConstants.videoPosterDefaultHeight;
        frame10Bit = Uint16List(frameWidth * frameHeight * 3);
        frame10Bit.fillRange(
          0,
          frame10Bit.length,
          AppConstants.log10BitMidGrayValue,
        );
      }

      final gradedRgb8 = _bridge.developLogVideoFrame(
        logFrame10Bit: frame10Bit,
        width: frameWidth,
        height: frameHeight,
        recipe: effectiveRecipe,
        source: resolvedLogSource,
      );

      if (gradedRgb8.isNotEmpty) {
        gradedPoster = encodeRgb8ToBmp(
          rgbBytes: gradedRgb8,
          width: frameWidth,
          height: frameHeight,
        );
      }
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: log video frame grading failed for ${sourceClip.id}: $err',
      );
    }

    final devIndex = _captureCounter;
    _captureCounter += 1;
    final developedId = '${sourceClip.id}-DEV-$devIndex';
    final baseStem = sourceClip.videoFilePath.endsWith('.mp4')
        ? sourceClip.videoFilePath.substring(
            0,
            sourceClip.videoFilePath.length - 4,
          )
        : sourceClip.videoFilePath;
    final gradedPath = '${baseStem}_graded_${effectiveStockId.name}_$devIndex.mp4';

    final developedClip = VideoRollItem(
      id: developedId,
      capturedAt: DateTime.now().toUtc().add(const Duration(milliseconds: 1)),
      videoFilePath: gradedPath,
      posterBmpBytes: gradedPoster,
      width: sourceClip.width,
      height: sourceClip.height,
      fps: sourceClip.fps,
      duration: sourceClip.duration,
      droppedFrames: sourceClip.droppedFrames,
      is10BitLog: false,
      logSourceLabel: sourceClip.logSourceLabel,
      stockId: effectiveStockId,
      recipeSnapshot: effectiveRecipe,
      developedFromLogClipId: sourceClip.id,
    );

    final updatedClips = <VideoRollItem>[
      developedClip,
      ..._currentState.capturedVideoClips,
    ];
    _setState(
      _currentState.copyWith(
        activeStockId: effectiveStockId,
        activeRecipe: effectiveRecipe,
        capturedVideoClips: updatedClips,
        selectedVideoClipId: developedClip.id,
      ),
    );
    return developedClip;
  }

  /// Resolves the hardware log source from a label string (`S13.3`).
  static HardwareLogSource _resolveHardwareLogSource(String label) {
    final lower = label.toLowerCase();
    if (lower.contains('apple')) {
      return HardwareLogSource.appleLog;
    }
    if (lower.contains('hlg')) {
      return HardwareLogSource.hlg10;
    }
    return HardwareLogSource.filmicLogFromRaw;
  }
}

