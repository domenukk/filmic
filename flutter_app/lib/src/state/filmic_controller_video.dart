part of 'filmic_controller.dart';

/// S7 Video Capture & S7b 10-Bit Log Video controller actions:
/// - Switching between `CaptureMode.photo` and `CaptureMode.video` (with 180° shutter default `1/60` for 30fps)
/// - Hardware capability gating for 10-bit Log (`canEnableLogRecording`)
/// - 10-bit Log recording toggle and one-tap `'FLAT'` monitoring view toggle
/// - Recording state machine (`RecordingIdle -> RecordingArming -> RecordingActive -> RecordingFinalizing -> RecordingSaved`)
/// - Unified Darkroom roll (`PhotoRollItem` + `VideoRollItem`), inline playback, and non-destructive Log clip development
class _VideoRecordingTracker {
  /// Stamped only once `RecordingArming` finishes (e.g. after any microphone
  /// permission prompt resolves and the native encoder actually starts), so
  /// arming wait time is never counted into the `REC` elapsed timer.
  DateTime? activeStartedAt;
  bool cancelledWhileArming = false;
  bool hasExplicitElapsedOverride = false;

  /// The native recorder runs an Apple Log clip, which keeps its camera.
  bool appleLogClip = false;

  /// True when recording started without audio because OS mic permission is off.
  bool audioMutedByPermission = false;

  /// Effective target frame rate chosen for this recording session.
  int targetFps = FilmicStudioControllerVideoX.defaultCinemaFps;

  /// Clockwise orientation degrees snapshotted when recording started.
  int captureOrientationDegrees = 0;

  /// Native video file path allocated by `startVideoRecording` for WAL cleanup.
  String? activeVideoFilePath;

  /// Native XMP sidecar path allocated by `startVideoRecording` for cancel cleanup.
  String? activeXmpSidecarPath;
  Timer? elapsedTimer;
  final List<Uint8List> recordedFrameBmps = <Uint8List>[];
  int _recordedFrameBytes = 0;

  void markActiveStarted() {
    activeStartedAt = DateTime.now();
  }

  void cancelTimer() {
    elapsedTimer?.cancel();
    elapsedTimer = null;
  }

  /// Keeps [bmp] for inline playback while both the frame count and the byte
  /// budget allow it (high-resolution live frames are several MB each).
  void retainFrame(
    Uint8List bmp, {
    required int maxFrames,
    required int maxBytes,
  }) {
    if (bmp.isEmpty ||
        recordedFrameBmps.length >= maxFrames ||
        _recordedFrameBytes + bmp.length > maxBytes) {
      return;
    }
    recordedFrameBmps.add(bmp);
    _recordedFrameBytes += bmp.length;
  }
}

final Expando<_VideoRecordingTracker> _videoRecordingTracker =
    Expando<_VideoRecordingTracker>('videoRecordingTracker');
final Expando<double> _shutterSpeedBeforeVideoMode = Expando<double>(
  'shutterSpeedBeforeVideoMode',
);

extension FilmicStudioControllerVideoX on FilmicStudioController {
  /// Default cinema frame rate (fps) when entering `CaptureMode.video` (`S7`).
  static const int defaultCinemaFps = 30;

  /// Default 180-degree shutter speed (`1 / (2 * 30)` = `1/60 s`) when entering `CaptureMode.video` (`S7`).
  static const double defaultVideo180ShutterSpeedS =
      1.0 / (2 * defaultCinemaFps);

  /// Default recorded clip size (`S7`): 1080p.
  static const int defaultClipWidth = 1920;
  static const int defaultClipHeight = 1080;

  /// Maximum number of graded preview frames retained in memory for inline Darkroom video playback.
  static const int _maxInlinePlaybackFrames = 60;

  /// Memory budget of those frames (about 15 high-resolution or 60 compact
  /// live frames).
  static const int _maxInlinePlaybackBytes =
      32 * AppConstants.bytesPerKilobyte * AppConstants.bytesPerKilobyte;
  static const Duration _minInitialClipDuration = Duration(seconds: 1);
  static const Duration _liveRecTimerTickInterval = Duration(milliseconds: 200);

  (FilmRecipe, ToneCurveSamples, bool) _syncRecipeLogMode({
    required bool logEnabled,
  }) {
    final targetLogMode =
        (logEnabled ? SensorLogMode.acesCct : SensorLogMode.linearScene)
            .toRust();
    if (_currentState.activeRecipe.logMode == targetLogMode) {
      return (
        _currentState.activeRecipe,
        _currentState.toneCurveSamples,
        false,
      );
    }
    final nextRecipe = _bridge.sanitize(
      _currentState.activeRecipe.copyWith(logMode: targetLogMode),
    );
    return (nextRecipe, _bridge.evaluateToneCurves(nextRecipe), true);
  }

  /// Switches between `CaptureMode.photo` and `CaptureMode.video` (or any [CaptureMode]) (`S7`).
  ///
  /// When switching to [CaptureMode.video], defaults UI shutter speed to the 180° rule
  /// (`1 / (2 * fps)` = `1/60` for 30fps) without forcing hardware manual exposure off AE.
  void setCaptureMode(CaptureMode mode) {
    final wasRecording = _isRecordingActiveOrArming;
    if (wasRecording) {
      unawaited(stopVideoCapture());
    }
    if (mode == CaptureMode.video) {
      if (_currentState.captureMode != CaptureMode.video) {
        _shutterSpeedBeforeVideoMode[this] = _currentState.shutterSpeedS;
      }
      final prefs = _currentState.proStudioPrefs;
      final targetFps = prefs.proVideoFrameRate.fps;
      final shutterDenom = _bridge.default180DegreeShutterDenominator(
        targetFps,
      );
      final targetShutterS =
          prefs.proVideoShutterAngle.shutterSpeedSecondsFor(targetFps) ??
          (_currentState.isAutoExposure
              ? 1.0 / shutterDenom
              : _currentState.shutterSpeedS);
      final (nextRecipe, nextCurves, _) = _syncRecipeLogMode(
        logEnabled: _currentState.logRecordingEnabled,
      );
      _setStateResyncingEditDocument(
        _currentState.copyWith(
          captureMode: CaptureMode.video,
          shutterSpeedS: targetShutterS,
          activeRecipe: nextRecipe,
          toneCurveSamples: nextCurves,
        ),
      );
      _refreshViewfinder();
      syncHardwareFlashConfiguration();
      if (!wasRecording) {
        unawaited(_syncNativeVideoMode());
      }
      return;
    }
    final wasVideoMode = _currentState.captureMode == CaptureMode.video;
    final restoredShutterSpeedS = wasVideoMode
        ? (_shutterSpeedBeforeVideoMode[this] ??
              AppConstants.defaultShutterSpeedS)
        : _currentState.shutterSpeedS;
    if (wasVideoMode) {
      _shutterSpeedBeforeVideoMode[this] = null;
    }
    final (nextRecipe, nextCurves, needsLinearRestore) = _syncRecipeLogMode(
      logEnabled: false,
    );
    final wasFlatView = _currentState.logFlatViewEnabled;
    final nextPreferredSingle = mode.isSingleShotPhoto
        ? mode
        : _currentState.preferredSinglePhotoMode;
    _setStateResyncingEditDocument(
      _currentState.copyWith(
        captureMode: mode,
        preferredSinglePhotoMode: nextPreferredSingle,
        shutterSpeedS: restoredShutterSpeedS,
        recordingState: wasRecording
            ? _currentState.recordingState
            : const RecordingIdle(),
        logFlatViewEnabled: false,
        activeRecipe: nextRecipe,
        toneCurveSamples: nextCurves,
      ),
    );
    if (wasVideoMode || needsLinearRestore || wasFlatView) {
      _refreshViewfinder();
    }
    syncHardwareFlashConfiguration();
    if (!wasRecording) {
      unawaited(_syncNativeVideoMode());
    }
  }

  /// Returns from an active special mode (`Video`, `Double Exp`, `HDR Bracket`,
  /// `Low-Light Stack`) directly to the photographer's preferred single-shot
  /// photo format (`JPEG + DNG` or `JPEG Only`).
  void returnToSinglePhotoMode() {
    final preferred = _currentState.preferredSinglePhotoMode;
    setCaptureMode(preferred.isSingleShotPhoto ? preferred : CaptureMode.photo);
  }

  /// Updates the photographer's preferred single-shot photo format
  /// (`JPEG + DNG` or `JPEG Only`).
  ///
  /// Switches [FilmicStudioState.captureMode] immediately when already in
  /// single-shot photo mode; otherwise updates
  /// [FilmicStudioState.preferredSinglePhotoMode] without exiting an active
  /// special mode (`Double Exp`, `HDR`, `4× RAW`, or `Video`).
  void setPreferredSinglePhotoFormat(CaptureMode format) {
    final normalized = format.isSingleShotPhoto ? format : CaptureMode.photo;
    if (_currentState.captureMode.isSingleShotPhoto) {
      setCaptureMode(normalized);
      return;
    }
    if (_currentState.preferredSinglePhotoMode == normalized) {
      return;
    }
    _setState(_currentState.copyWith(preferredSinglePhotoMode: normalized));
  }

  int? _resolveLockedVideoExposureTimeNs(int fps) {
    final lockedShutterS = _currentState.proStudioPrefs.proVideoShutterAngle
        .shutterSpeedSecondsFor(fps);
    if (lockedShutterS != null) {
      return (lockedShutterS * AppConstants.nanosecondsPerSecond).round();
    }
    if (!_currentState.isAutoExposure && _currentState.shutterSpeedS > 0.0) {
      return (_currentState.shutterSpeedS * AppConstants.nanosecondsPerSecond)
          .round();
    }
    return null;
  }

  /// Keeps the native camera in step with video mode, Log toggle, FPS, OIS/EIS,
  /// and locked shutter angle (`S7`, `S7b`) ahead of pressing Record.
  Future<void> _syncNativeVideoMode() async {
    if (_currentState.feedSourceMode !=
            CameraFeedSourceMode.webOrDeviceCamera ||
        !_cameraService.isLiveCameraStreaming ||
        _isRecordingActiveOrArming ||
        _currentState.recordingState is RecordingFinalizing ||
        _cameraService.isRecordingVideo) {
      return;
    }
    final inVideoMode = _currentState.captureMode == CaptureMode.video;
    final wantsLog =
        inVideoMode &&
        _currentState.canEnableLogRecording &&
        _currentState.logRecordingEnabled;
    final prefs = _currentState.proStudioPrefs;
    final fps = prefs.proVideoFrameRate.fps;
    final changed = await _cameraService.configureVideoMode(
      record10BitLog: wantsLog,
      width: defaultClipWidth,
      height: defaultClipHeight,
      fps: fps,
      inVideoMode: inVideoMode,
      videoStabilizationMode: inVideoMode ? prefs.videoStabilizationMode : null,
      exposureTimeNs: inVideoMode
          ? _resolveLockedVideoExposureTimeNs(fps)
          : null,
      lock180ShutterAngle:
          inVideoMode &&
          prefs.proVideoShutterAngle == ProVideoShutterAngle.deg180,
    );
    if (changed) {
      _setState(
        _currentState.copyWith(
          hardwareCapabilities: _cameraService.capabilities,
        ),
      );
      syncHardwareFlashConfiguration();
    }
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
        logRecordingEnabled: available
            ? _currentState.logRecordingEnabled
            : false,
        logFlatViewEnabled: available
            ? _currentState.logFlatViewEnabled
            : false,
      ),
    );
  }

  /// Toggles 10-bit Log video recording when [FilmicStudioState.canEnableLogRecording] is `true` (`S7b`).
  ///
  /// Ignored while a clip is arming or recording: the encoding is fixed for
  /// the whole clip.
  void toggleLogRecording() {
    if (_isRecordingActiveOrArming) {
      return;
    }
    _hasExplicitLogRecordingPreference = true;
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
    final (nextRecipe, nextCurves, _) = _syncRecipeLogMode(
      logEnabled: nextEnabled && _currentState.captureMode == CaptureMode.video,
    );
    _setStateResyncingEditDocument(
      _currentState.copyWith(
        logRecordingEnabled: nextEnabled,
        logFlatViewEnabled: nextEnabled
            ? _currentState.logFlatViewEnabled
            : false,
        activeRecipe: nextRecipe,
        toneCurveSamples: nextCurves,
      ),
    );
    _refreshViewfinder();
    unawaited(_syncNativeVideoMode());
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
    if (_isRecordingActiveOrArming) {
      return stopVideoCapture();
    }
    return startVideoCapture();
  }

  /// Starts an `S7` / `S7b` video recording session:
  /// transitions `RecordingIdle -> RecordingArming -> RecordingActive(Duration.zero, 0)`.
  Future<void> startVideoCapture({
    int width = defaultClipWidth,
    int height = defaultClipHeight,
    int? fps,
  }) async {
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.shutterThump));
    final prefs = _currentState.proStudioPrefs;
    final requestedFps = fps ?? prefs.proVideoFrameRate.fps;
    final effectiveFps = requestedFps < 1 ? defaultCinemaFps : requestedFps;
    final shutterDenom = _bridge.default180DegreeShutterDenominator(
      effectiveFps,
    );
    final lockedAngleShutterS = prefs.proVideoShutterAngle
        .shutterSpeedSecondsFor(effectiveFps);
    final effectiveShutterS =
        lockedAngleShutterS ??
        (_currentState.isAutoExposure
            ? 1.0 / shutterDenom
            : _currentState.shutterSpeedS);
    final tracker = _VideoRecordingTracker()
      ..targetFps = effectiveFps
      ..captureOrientationDegrees = _currentState.captureOrientation.degrees;
    _videoRecordingTracker[this]?.cancelTimer();
    _videoRecordingTracker[this] = tracker;
    updateLiveAudioTelemetry(LiveAudioLevelTelemetry.silent);
    _setState(
      _currentState.copyWith(
        shutterSpeedS: _currentState.captureMode == CaptureMode.video
            ? effectiveShutterS
            : _currentState.shutterSpeedS,
        recordingState: const RecordingArming(),
      ),
    );

    // Never hold the record press for a GPS fix: tag the clip with the last
    // known fix and refresh in the background for the next capture.
    if (_currentState.gpsTaggingMode == GpsTaggingMode.on && !kIsWeb) {
      unawaited(refreshGpsLocation());
    }
    final recordLog =
        _currentState.canEnableLogRecording &&
        _currentState.logRecordingEnabled;
    if (_currentState.feedSourceMode ==
            CameraFeedSourceMode.webOrDeviceCamera &&
        _cameraService.isLiveCameraStreaming) {
      if (!await _startHardwareVideoRecordingIfStreaming(
        tracker: tracker,
        width: width,
        height: height,
        fps: effectiveFps,
        recordLog: recordLog,
      )) {
        return;
      }
    }

    if (tracker.cancelledWhileArming ||
        !identical(_videoRecordingTracker[this], tracker)) {
      tracker.cancelTimer();
      RecordedVideoClip? cancelledClip;
      if (_cameraService.isRecordingVideo) {
        try {
          cancelledClip = await _cameraService.stopVideoRecording();
        } on Object catch (err, st) {
          debugPrint(
            'FilmicStudioController: cleanup stop after cancelled arming failed: $err\n$st',
          );
        } finally {
          _syncRecordingCapabilities();
        }
      }
      await _discardCancelledArmingVideoArtifacts(<String?>[
        tracker.activeVideoFilePath,
        tracker.activeXmpSidecarPath,
        cancelledClip?.videoFilePath,
        cancelledClip?.xmpSidecarPath,
      ]);
      return;
    }

    tracker.markActiveStarted();
    final initialBmp = _currentState.logRecordingEnabled
        ? _currentState.liveFrame?.ungradedBmpBytes
        : _currentState.liveFrame?.gradedBmpBytes;
    if (initialBmp != null) {
      tracker.retainFrame(
        initialBmp,
        maxFrames: _maxInlinePlaybackFrames,
        maxBytes: _maxInlinePlaybackBytes,
      );
    }
    _setState(
      _currentState.copyWith(
        recordingState: RecordingActive(
          elapsed: Duration.zero,
          droppedFrames: 0,
          audioMutedByPermission: tracker.audioMutedByPermission,
        ),
      ),
    );
    if (!_captureWorker.runsSynchronouslyInTests) {
      tracker.elapsedTimer = Timer.periodic(
        _liveRecTimerTickInterval,
        (_) => _tickLiveRecordingElapsed(tracker),
      );
    }
  }

  void _tickLiveRecordingElapsed(_VideoRecordingTracker tracker) {
    if (!identical(_videoRecordingTracker[this], tracker)) {
      tracker.cancelTimer();
      return;
    }
    final currentRec = _currentState.recordingState;
    if (currentRec is! RecordingActive) {
      tracker.cancelTimer();
      return;
    }
    final startedAt = tracker.activeStartedAt;
    if (!tracker.hasExplicitElapsedOverride && startedAt != null) {
      _setState(
        _currentState.copyWith(
          recordingState: RecordingActive(
            elapsed: DateTime.now().difference(startedAt),
            droppedFrames: currentRec.droppedFrames,
            audioMutedByPermission: currentRec.audioMutedByPermission,
          ),
        ),
      );
    }
  }

  Future<bool> _startHardwareVideoRecordingIfStreaming({
    required _VideoRecordingTracker tracker,
    required int width,
    required int height,
    required int fps,
    required bool recordLog,
  }) async {
    if (_currentState.feedSourceMode !=
            CameraFeedSourceMode.webOrDeviceCamera ||
        !_cameraService.isLiveCameraStreaming) {
      return true;
    }
    try {
      final proAngle = _currentState.proStudioPrefs.proVideoShutterAngle;
      final exposureTimeNsOverride = _resolveLockedVideoExposureTimeNs(fps);
      final captureGps =
          _currentState.gpsTaggingMode == GpsTaggingMode.on &&
              _currentState.gpsFixStatus == GpsFixStatus.locked
          ? _currentState.lastGpsCoordinates
          : null;
      final started = await _cameraService.startVideoRecording(
        VideoRecordingRequest(
          resolution: VideoResolutionPreset.fromDimensions(width, height),
          fps: VideoFrameRate.fromFps(fps),
          orientationDegrees: _currentState.captureOrientation.degrees,
          record10BitLog: recordLog,
          logSource: recordLog
              ? _resolveEffectiveLogSource()
              : HardwareLogSource.none,
          recipeJson: _bridge.toJson(
            _currentState.effectiveLiveOrCaptureRecipe,
          ),
          gps: captureGps,
          outputDirectory: _ref
              .read(storageLocationsProvider)
              .videoNegativesDir,
          flashMode: _currentState.effectiveFlashMode,
          exposureTimeNsOverride: exposureTimeNsOverride,
          lock180ShutterAngle: proAngle == ProVideoShutterAngle.deg180,
          stabilizationMode:
              _currentState.proStudioPrefs.videoStabilizationMode,
          audioInputMode: _currentState.proStudioPrefs.proAudioInputMode,
        ),
      );
      if (started) {
        final startedInfo = _cameraService.lastStartedVideoRecording;
        if (startedInfo != null &&
            startedInfo.videoFilePath.trim().isNotEmpty) {
          tracker.activeVideoFilePath = startedInfo.videoFilePath;
          tracker.activeXmpSidecarPath = startedInfo.xmpSidecarPath;
          if (!tracker.cancelledWhileArming &&
              identical(_videoRecordingTracker[this], tracker)) {
            await _persistActiveVideoRecordingWal(startedInfo, gps: captureGps);
          }
        }
      }
      tracker.appleLogClip =
          recordLog &&
          _resolveEffectiveLogSource() == HardwareLogSource.appleLog;
      tracker.audioMutedByPermission =
          _cameraService.lastRecordingAudioPermissionDenied;
      _syncRecordingCapabilities();
      return true;
    } on Object catch (err) {
      _syncRecordingCapabilities();
      tracker.cancelTimer();
      if (identical(_videoRecordingTracker[this], tracker)) {
        _videoRecordingTracker[this] = null;
        _setState(
          _currentState.copyWith(
            recordingState: RecordingFailed(reason: err.toString()),
          ),
        );
      }
      return false;
    }
  }

  /// Mirrors whether the running camera may switch lenses or capture stills
  /// mid-recording (e.g. an Apple Log or exclusive Android HLG10 session locks
  /// the camera and may omit a JPEG stream) into the state the shutter deck
  /// reads.
  void _syncRecordingCapabilities() {
    final canSwitch = _cameraService.supportsCameraSwitchWhileRecording;
    final canShootStill = _cameraService.supportsStillCaptureWhileRecording;
    final caps = _currentState.hardwareCapabilities;
    if (caps.supportsCameraSwitchWhileRecording == canSwitch &&
        caps.supportsStillCaptureWhileRecording == canShootStill) {
      return;
    }
    _setState(
      _currentState.copyWith(
        hardwareCapabilities: caps.copyWith(
          supportsCameraSwitchWhileRecording: canSwitch,
          supportsStillCaptureWhileRecording: canShootStill,
        ),
      ),
    );
  }

  /// Advances the active recording timer and dropped-frame counter (`S7`).
  void advanceRecordingElapsed(Duration elapsed, {int droppedFrames = 0}) {
    final tracker = _videoRecordingTracker[this];
    if (tracker != null) {
      tracker.hasExplicitElapsedOverride = true;
    }
    final existingRec = _currentState.recordingState;
    final preservedMuted = existingRec is RecordingActive
        ? existingRec.audioMutedByPermission
        : (tracker?.audioMutedByPermission ?? false);
    _setState(
      _currentState.copyWith(
        recordingState: RecordingActive(
          elapsed: elapsed,
          droppedFrames: droppedFrames,
          audioMutedByPermission: preservedMuted,
        ),
      ),
    );
  }

  /// Retains [gradedBmpBytes] for inline Darkroom playback and returns the
  /// updated [RecordingState] (preserving `audioMutedByPermission`) without
  /// calling `_setState`, allowing the live frame pipeline to coalesce frame,
  /// audio VU, and recording-elapsed updates into one atomic notification.
  RecordingState _captureLiveVideoFrameForAtomicState(
    Uint8List gradedBmpBytes,
  ) {
    final currentRec = _currentState.recordingState;
    if (currentRec is! RecordingActive) {
      return currentRec;
    }
    final tracker = _videoRecordingTracker[this];
    if (tracker == null) {
      return currentRec;
    }
    tracker.retainFrame(
      gradedBmpBytes,
      maxFrames: _maxInlinePlaybackFrames,
      maxBytes: _maxInlinePlaybackBytes,
    );
    final startedAt = tracker.activeStartedAt;
    if (!tracker.hasExplicitElapsedOverride && startedAt != null) {
      return RecordingActive(
        elapsed: DateTime.now().difference(startedAt),
        droppedFrames: currentRec.droppedFrames,
        audioMutedByPermission: currentRec.audioMutedByPermission,
      );
    }
    return currentRec;
  }

  /// Called when a live viewfinder frame is developed while video recording is active.
  void _recordLiveVideoFrame(Uint8List gradedBmpBytes) {
    final nextRec = _captureLiveVideoFrameForAtomicState(gradedBmpBytes);
    if (!identical(nextRec, _currentState.recordingState)) {
      _setState(_currentState.copyWith(recordingState: nextRec));
    }
  }

  /// Stops the active video recording session (`S7` & `S7b`):
  /// transitions `RecordingActive -> RecordingFinalizing -> RecordingSaved(clipId)`
  /// and appends a [VideoRollItem] to [FilmicStudioState.capturedVideoClips].
  Future<void> stopVideoCapture() async {
    final currentRec = _currentState.recordingState;
    final tracker = _videoRecordingTracker[this];
    tracker?.cancelTimer();
    _videoRecordingTracker[this] = null;
    if (currentRec is RecordingArming) {
      tracker?.cancelledWhileArming = true;
      _setState(_currentState.copyWith(recordingState: const RecordingIdle()));
      return;
    }

    final initialDuration = _resolveInitialDuration(currentRec, tracker);
    final recordedDroppedFrames = currentRec is RecordingActive
        ? currentRec.droppedFrames
        : 0;

    _setState(
      _currentState.copyWith(recordingState: const RecordingFinalizing()),
    );

    final clipNumber = _captureCounter;
    _captureCounter += 1;
    final clipId = 'VID-${clipNumber.toString().padLeft(4, '0')}';
    final recordLog =
        _currentState.canEnableLogRecording &&
        _currentState.logRecordingEnabled;
    final rollDir = _ref.read(storageLocationsProvider).rollDir;

    final trackerPosterBmp =
        tracker != null && tracker.recordedFrameBmps.isNotEmpty
        ? tracker.recordedFrameBmps.last
        : null;
    final liveBmp =
        trackerPosterBmp ??
        (_currentState.logFlatViewEnabled
            ? _currentState.liveFrame?.ungradedBmpBytes
            : _currentState.liveFrame?.gradedBmpBytes);

    final _StoppedVideoClipData clipData;
    if (_cameraService.isRecordingVideo) {
      try {
        clipData = await _stopHardwareVideoSession(
          rollDir: rollDir,
          clipId: clipId,
          liveBmp: liveBmp,
          initialDuration: initialDuration,
          initialDroppedFrames: recordedDroppedFrames,
          tracker: tracker,
        );
        _syncRecordingCapabilities();
      } on Object catch (err) {
        _syncRecordingCapabilities();
        unawaited(
          _clearPendingVideoRecordingIfNoValidFile(
            tracker?.activeVideoFilePath,
          ),
        );
        _setState(
          _currentState.copyWith(
            recordingState: RecordingFailed(reason: err.toString()),
          ),
        );
        return;
      }
    } else {
      clipData = await _stopSimulatedVideoSession(
        rollDir: rollDir,
        clipId: clipId,
        recordLog: recordLog,
        liveBmp: liveBmp,
        initialDuration: initialDuration,
        initialDroppedFrames: recordedDroppedFrames,
        fps:
            tracker?.targetFps ??
            _currentState.proStudioPrefs.proVideoFrameRate.fps,
        orientationDegrees:
            tracker?.captureOrientationDegrees ??
            _currentState.captureOrientation.degrees,
      );
      if (_session == null) {
        return;
      }
    }

    final item = _buildStoppedVideoRollItem(
      clipId: clipId,
      clipData: clipData,
      tracker: tracker,
    );

    updateLiveAudioTelemetry(LiveAudioLevelTelemetry.silent);
    _finalizeVideoRecording(item, clipId);
    if (item.fileStatus == VideoClipFileStatus.recorded) {
      if (_cameraService.supportsVideoDevelop) {
        unawaited(developVideoClip(clipId));
      } else if (!_currentState.filmRollSession.arePreviewsHidden) {
        unawaited(_autoSaveVideoClipToSystemLibrary(item));
      }
    }
    // A mode or Log change made while recording could not reach the camera.
    unawaited(_syncNativeVideoMode());
  }

  Future<_StoppedVideoClipData> _stopHardwareVideoSession({
    required String rollDir,
    required String clipId,
    required Uint8List? liveBmp,
    required Duration initialDuration,
    required int initialDroppedFrames,
    required _VideoRecordingTracker? tracker,
  }) async {
    final hwClip = await _cameraService.stopVideoRecording();
    final rollVideosDir = joinPlatformStoragePath(
      rollDir,
      StorageConstants.videoNegativesSubdir,
    );
    final relocatedVideoPath =
        await _adoptPurgeableFile(hwClip.videoFilePath, rollVideosDir) ??
        hwClip.videoFilePath;
    final relocatedXmpPath = hwClip.xmpSidecarPath != null
        ? (await _adoptPurgeableFile(hwClip.xmpSidecarPath, rollVideosDir) ??
              hwClip.xmpSidecarPath)
        : null;
    var duration = initialDuration;
    if (hwClip.durationMs > 0 &&
        (tracker == null || !tracker.hasExplicitElapsedOverride)) {
      duration = Duration(milliseconds: hwClip.durationMs);
    }
    final dropped = hwClip.droppedFrames > initialDroppedFrames
        ? hwClip.droppedFrames
        : initialDroppedFrames;
    final isLog = hwClip.is10BitLog;
    final defaultXmp = isLog
        ? joinPlatformStoragePath(rollDir, '$clipId.xmp')
        : null;
    return (
      width: hwClip.width,
      height: hwClip.height,
      fps: hwClip.fps,
      videoFilePath: relocatedVideoPath,
      fileStatus: VideoClipFileStatus.recorded,
      xmpSidecarPath: relocatedXmpPath ?? defaultXmp,
      recordedDuration: duration,
      recordedDroppedFrames: dropped,
      orientationDegrees: hwClip.orientationDegrees,
      posterBmpBytes: _resolvePosterBmpBytes(liveBmp, hwClip.posterBmpBytes),
      is10BitLog: isLog,
      logSource: isLog ? hwClip.logSource : HardwareLogSource.none,
    );
  }

  Future<_StoppedVideoClipData> _stopSimulatedVideoSession({
    required String rollDir,
    required String clipId,
    required bool recordLog,
    required Uint8List? liveBmp,
    required Duration initialDuration,
    required int initialDroppedFrames,
    required int fps,
    required int orientationDegrees,
  }) async {
    final posterBmp = await _resolveSimulatedPosterBmp(
      liveBmp,
      recordLog: recordLog,
    );
    return (
      width: defaultClipWidth,
      height: defaultClipHeight,
      fps: fps,
      videoFilePath: joinPlatformStoragePath(rollDir, '$clipId.mp4'),
      fileStatus: VideoClipFileStatus.placeholder,
      xmpSidecarPath: recordLog
          ? joinPlatformStoragePath(rollDir, '$clipId.xmp')
          : null,
      recordedDuration: initialDuration,
      recordedDroppedFrames: initialDroppedFrames,
      orientationDegrees: orientationDegrees,
      posterBmpBytes: posterBmp,
      is10BitLog: recordLog,
      logSource: recordLog
          ? _resolveEffectiveLogSource(null, _currentState.logSourceLabel)
          : HardwareLogSource.none,
    );
  }

  VideoRollItem _buildStoppedVideoRollItem({
    required String clipId,
    required _StoppedVideoClipData clipData,
    required _VideoRecordingTracker? tracker,
  }) {
    final poster = clipData.posterBmpBytes;
    final recordedFrames =
        (tracker != null && tracker.recordedFrameBmps.isNotEmpty)
        ? List<Uint8List>.unmodifiable(tracker.recordedFrameBmps)
        : (poster.isNotEmpty ? <Uint8List>[poster] : const <Uint8List>[]);
    final shutterInstant = _snapshotShutterInstant();
    final exportBasename = FmcMediaNaming.nextUniqueBasenameFromTimestamp(
      shutterInstant.timestamp,
      _allExistingExportBasenames(),
    );
    return VideoRollItem(
      id: clipId,
      capturedAt: shutterInstant.instant.toUtc(),
      utcOffsetMinutes: shutterInstant.timestamp.utcOffsetMinutes,
      videoFilePath: clipData.videoFilePath,
      fileStatus: clipData.fileStatus,
      xmpSidecarPath: clipData.xmpSidecarPath,
      posterBmpBytes: poster,
      rawLogPosterBmpBytes: clipData.is10BitLog && poster.isNotEmpty
          ? poster
          : null,
      width: clipData.width,
      height: clipData.height,
      fps: clipData.fps,
      duration: clipData.recordedDuration,
      droppedFrames: clipData.recordedDroppedFrames,
      orientationDegrees: clipData.orientationDegrees,
      is10BitLog: clipData.is10BitLog,
      logSource: clipData.logSource,
      logSourceLabel: _currentState.logSourceLabel,
      stockId: _currentState.activeStockId,
      pushPullStop: _currentState.activePushPullStop,
      recipeSnapshot: clipData.fileStatus == VideoClipFileStatus.recorded
          ? _currentState.effectiveLiveOrCaptureRecipe
          : _currentState.activeRecipe,
      recordedFrameBmps: recordedFrames,
      exportBasename: exportBasename,
      pendingLibraryAutoSave:
          clipData.fileStatus == VideoClipFileStatus.recorded &&
          !kIsWeb &&
          !_currentState.filmRollSession.arePreviewsHidden,
      hasUnsavedEdits: kIsWeb,
    );
  }

  Duration _resolveInitialDuration(
    RecordingState currentRec,
    _VideoRecordingTracker? tracker,
  ) {
    if (currentRec is RecordingActive) {
      if (currentRec.elapsed > Duration.zero) {
        return currentRec.elapsed;
      }
      final startedAt = tracker?.activeStartedAt;
      if (startedAt != null) {
        final wallElapsed = DateTime.now().difference(startedAt);
        if (wallElapsed >= _minInitialClipDuration) {
          return wallElapsed;
        }
      }
    }
    return _minInitialClipDuration;
  }

  Uint8List _resolvePosterBmpBytes(Uint8List? liveBmp, Uint8List hwPoster) {
    if (hwPoster.isNotEmpty) {
      return hwPoster;
    }
    if (liveBmp != null && liveBmp.isNotEmpty) {
      return liveBmp;
    }
    return Uint8List(0);
  }

  Future<Uint8List> _resolveSimulatedPosterBmp(
    Uint8List? liveBmp, {
    bool recordLog = false,
  }) {
    if (liveBmp != null && liveBmp.isNotEmpty) {
      return SynchronousFuture<Uint8List>(liveBmp);
    }
    final state = _currentState;
    final benchSize = FilmicBridgeService.simulatedBenchFrameSize(
      isLandscape: state.isLandscape,
    );
    final task = _buildSimulatedPosterBmpTask(
      scene: state.scenePreset,
      width: benchSize.width,
      height: benchSize.height,
      recipe: state.activeRecipe,
      stockId: state.activeStockId,
      shutterSpeedS: state.shutterSpeedS,
      focusDistanceM: state.focusDistanceM,
      timeSec: state.simulationTimeSec,
      recordLog: recordLog,
    );
    return _captureWorker.runsSynchronouslyInTests ||
            isNativeRustOffloadSynchronous
        ? SynchronousFuture<Uint8List>(task())
        : runNativeRustOffload(task, interactive: false);
  }
}
