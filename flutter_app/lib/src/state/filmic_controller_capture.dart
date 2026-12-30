part of 'filmic_controller.dart';

/// Shutter release orchestration, Darkroom re-development, and roll item
/// selection extension methods for [FilmicStudioController].
extension FilmicStudioControllerCaptureX on FilmicStudioController {
  /// Releases the shutter and executes the selected [CaptureMode] in Rust.
  ///
  /// When [CaptureMode.video] or an active video recording session is running,
  /// toggles video recording instead of taking a still photo.
  /// When [CameraFeedSourceMode.webOrDeviceCamera] is active in a still mode,
  /// captures from the device's real 16-bit `RAW_SENSOR` / DNG stack (`DngCreator`)
  /// first and automatically falls back to the hardware JPEG / RGB pipeline when
  /// the phone or selected lens does not support `RAW_SENSOR`.
  Future<void> triggerShutterCapture() async {
    if (_isSelfTimerCountdownActive) {
      cancelSelfTimer();
      return;
    }
    if (_activeCameraSwitchFuture == null &&
        _activeHardwareGrabCompleter == null) {
      if (_isCapturingStill) {
        return;
      }
      final cur = _currentState;
      if (_needsPreconditionCheck(cur, checkVideoOrRollPreconditions: true) &&
          await _handleVideoOrRollPreconditions(cur)) {
        return;
      }
      await _executeStillCapture();
      return;
    }
    await _executeStillCapture(checkVideoOrRollPreconditions: true);
  }

  /// Releases an in-flight shutter half-press AF/AE lock across native mobile,
  /// desktop, and Web cameras when a shutter touch-down or lever drag is aborted without firing.
  Future<bool> cancelShutterHalfPress() async {
    final cur = _currentState;
    if (cur.feedSourceMode != CameraFeedSourceMode.webOrDeviceCamera ||
        _isCapturingStill) {
      return false;
    }
    return _cameraService.cancelShutterHalfPress();
  }

  /// Cancels an active self-timer countdown promptly. Returns `true` when a
  /// countdown was running.
  bool cancelSelfTimer() {
    _selfTimerEpoch += 1;
    final timer = _selfTimerTickTimer;
    _selfTimerTickTimer = null;
    timer?.cancel();
    final completer = _selfTimerTickCompleter;
    _selfTimerTickCompleter = null;
    if (completer != null && !completer.isCompleted) {
      completer.complete();
    }
    if (!_isSelfTimerCountdownActive) {
      return false;
    }
    _isSelfTimerCountdownActive = false;
    final cur = _currentStateOrNull;
    if (cur != null && cur.captureStatus is CaptureStatusInProgress) {
      _setState(cur.copyWith(captureStatus: const CaptureStatusIdle()));
    }
    return true;
  }

  /// Captures a still photo directly, including while in [CaptureMode.video]
  /// or during an active video recording when [FilmicStudioState.canShootStillWhileRecording]
  /// is `true` (e.g. a still extracted from a live 10-bit Log video frame).
  Future<void> triggerStillCapture() async {
    if (_isSelfTimerCountdownActive) {
      cancelSelfTimer();
      return;
    }
    if (_activeCameraSwitchFuture == null &&
        _activeHardwareGrabCompleter == null) {
      if (_isCapturingStill) {
        return;
      }
      final cur = _currentState;
      if (_isRecordingActiveOrArming && !cur.canShootStillWhileRecording) {
        return;
      }
      if (cur.filmRollSession.isRollFinished && cur.filmRollSession.noPeeking) {
        await notifyBlockedShutterTap();
        return;
      }
    }
    await _executeStillCapture(checkStillPreconditions: true);
  }

  Future<void> _awaitPendingCameraSwitchAndGrab() async {
    while (_activeCameraSwitchFuture != null ||
        _activeHardwareGrabCompleter != null) {
      final pendingSwitch = _activeCameraSwitchFuture;
      if (pendingSwitch != null) {
        await pendingSwitch;
      }
      final pendingGrab = _activeHardwareGrabCompleter;
      if (pendingGrab != null && !pendingGrab.isCompleted) {
        await pendingGrab.future;
      } else if (_activeCameraSwitchFuture == null) {
        break;
      }
    }
  }

  Future<bool> _shouldAbortStillCapturePreconditions({
    required FilmicStudioState cur,
    required bool checkVideoOrRollPreconditions,
    required bool checkStillPreconditions,
  }) async {
    if (checkVideoOrRollPreconditions &&
        await _handleVideoOrRollPreconditions(cur)) {
      return true;
    }
    if (checkStillPreconditions) {
      if (_isRecordingActiveOrArming && !cur.canShootStillWhileRecording) {
        return true;
      }
      if (cur.filmRollSession.isRollFinished && cur.filmRollSession.noPeeking) {
        await notifyBlockedShutterTap();
        return true;
      }
    }
    return false;
  }

  bool _needsPreconditionCheck(
    FilmicStudioState cur, {
    bool checkVideoOrRollPreconditions = false,
    bool checkStillPreconditions = false,
  }) {
    if (checkVideoOrRollPreconditions) {
      return cur.captureMode == CaptureMode.video ||
          (cur.recordingState is RecordingActive ||
              cur.recordingState is RecordingArming) ||
          (cur.filmRollSession.isRollFinished &&
              cur.filmRollSession.noPeeking) ||
          (cur.feedSourceMode == CameraFeedSourceMode.webOrDeviceCamera &&
              cur.liveCameraStatus is! LiveCameraStreaming);
    }
    if (checkStillPreconditions) {
      return (_isRecordingActiveOrArming && !cur.canShootStillWhileRecording) ||
          (cur.filmRollSession.isRollFinished && cur.filmRollSession.noPeeking);
    }
    return false;
  }

  Future<void> _executeStillCapture({
    bool checkVideoOrRollPreconditions = false,
    bool checkStillPreconditions = false,
  }) async {
    final session = _session;
    if (session == null) {
      return;
    }
    if (_activeCameraSwitchFuture != null ||
        _activeHardwareGrabCompleter != null) {
      await _awaitPendingCameraSwitchAndGrab();
    }
    if (!identical(_session, session) || _isCapturingStill) {
      return;
    }
    final initialCur = _stateForSessionOrNull(session);
    if (initialCur == null) {
      return;
    }
    var cur = initialCur;
    if (_needsPreconditionCheck(
          cur,
          checkVideoOrRollPreconditions: checkVideoOrRollPreconditions,
          checkStillPreconditions: checkStillPreconditions,
        ) &&
        await _shouldAbortStillCapturePreconditions(
          cur: cur,
          checkVideoOrRollPreconditions: checkVideoOrRollPreconditions,
          checkStillPreconditions: checkStillPreconditions,
        )) {
      return;
    }
    // The precondition check yields to the event loop; background work (e.g. a
    // finished video develop or a roll hydration) may have updated the state
    // meanwhile, so never commit the shutter state on top of a stale snapshot.
    final postCheckCur = _stateForSessionOrNull(session);
    if (postCheckCur == null) {
      return;
    }
    cur = postCheckCur;
    int? autoLoadedRollNumber;
    if (cur.filmRollSession.isRollFinished && !cur.filmRollSession.noPeeking) {
      await rewindAndLoadNewRoll();
      final postRewindCur = _stateForSessionOrNull(session);
      if (postRewindCur == null) {
        return;
      }
      cur = postRewindCur;
      autoLoadedRollNumber = cur.filmRollSession.rollNumber;
    }
    if (!cur.canReleaseShutter) {
      return;
    }
    _disarmErrorStatusTimer();

    final shutterInstant = _snapshotShutterInstant();
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.shutterThump));
    final mode = cur.captureMode == CaptureMode.video
        ? CaptureMode.photo
        : cur.captureMode;
    _isCapturingStill = true;
    final grabCompleter =
        cur.feedSourceMode == CameraFeedSourceMode.webOrDeviceCamera
        ? Completer<void>()
        : null;
    if (grabCompleter != null) {
      _activeHardwareGrabCompleter = grabCompleter;
    }
    final shouldStartShutterAnimation =
        cur.canReleaseShutter && !_isLatentMultiExposurePass(cur, mode);
    final preallocatedFrameNumber = _preallocateShutterFrameNumber(
      shouldStartShutterAnimation: shouldStartShutterAnimation,
    );
    final (reservedExposure, nextRollSession) = preallocatedFrameNumber != null
        ? _reserveRollExposureForFrame(cur, preallocatedFrameNumber)
        : (null, cur.filmRollSession);
    _beginShutterCaptureState(
      cur: cur,
      nextRollSession: nextRollSession,
      shutterInstant: shutterInstant,
      shouldStartShutterAnimation: shouldStartShutterAnimation,
      preallocatedFrameNumber: preallocatedFrameNumber,
    );
    if (reservedExposure != null && reservedExposure.didAdvanceActiveRoll) {
      unawaited(_rollStore.persistRollSession(nextRollSession));
    }

    var shutterReleased = false;
    void releaseShutter() {
      if (shutterReleased) {
        return;
      }
      shutterReleased = true;
      if (grabCompleter != null) {
        if (identical(_activeHardwareGrabCompleter, grabCompleter)) {
          _activeHardwareGrabCompleter = null;
        }
        if (!grabCompleter.isCompleted) {
          grabCompleter.complete();
        }
      }
      _releaseStillShutterLock();
    }

    try {
      if (cur.selfTimer != SelfTimerDuration.off &&
          (kIsWeb ||
              !_captureWorker.runsSynchronouslyInTests ||
              _debugRunSelfTimerInTests)) {
        final timerEpoch = ++_selfTimerEpoch;
        _isSelfTimerCountdownActive = true;
        final bool completed;
        try {
          completed = await _runSelfTimerCountdownOrYield(
            cur,
            session: session,
            timerEpoch: timerEpoch,
          );
        } finally {
          if (_selfTimerEpoch == timerEpoch) {
            _isSelfTimerCountdownActive = false;
          }
        }
        final postCountdownCur = _stateForSessionOrNull(session);
        if (!completed ||
            _selfTimerEpoch != timerEpoch ||
            postCountdownCur == null ||
            !postCountdownCur.canReleaseShutter) {
          _abortStillCaptureAfterCountdown(
            session: session,
            preallocatedFrameNumber: preallocatedFrameNumber,
          );
          return;
        }
        cur = postCountdownCur;
      }
      await _dispatchPreparedStillCapture(
        cur: cur,
        mode: mode,
        reservedRollFrameNumber: reservedExposure?.rollFrameNumber,
        shutterInstant: shutterInstant,
        autoLoadedRollNumber: autoLoadedRollNumber,
        preallocatedFrameNumber: preallocatedFrameNumber,
        releaseShutter: releaseShutter,
      );
    } on Object catch (err) {
      _handleStillCaptureException(
        err,
        preallocatedFrameNumber,
        session: session,
      );
    } finally {
      releaseShutter();
    }
  }

  Future<void> _dispatchPreparedStillCapture({
    required FilmicStudioState cur,
    required CaptureMode mode,
    required int? reservedRollFrameNumber,
    required _ShutterInstant shutterInstant,
    required int? autoLoadedRollNumber,
    required int? preallocatedFrameNumber,
    required VoidCallback releaseShutter,
  }) async {
    final (baseRecipe, recipe) = _resolveShutterCaptureRecipes(
      cur,
      reservedRollFrameNumber: reservedRollFrameNumber,
    );
    final stockId = cur.activeStockId;
    final stockPreset = cur.activeStockPreset;
    if (cur.feedSourceMode == CameraFeedSourceMode.webOrDeviceCamera) {
      if (!cur.canReleaseShutter) {
        throw StateError(StringConstants.liveCameraNotStreaming);
      }
      await _captureFromActiveHardwareCamera(
        mode: mode == CaptureMode.photo ? CaptureMode.singleRawDng : mode,
        recipe: recipe,
        baseRecipe: baseRecipe,
        stockId: stockId,
        stockPreset: stockPreset,
        shutterInstant: shutterInstant,
        autoLoadedRollNumber: autoLoadedRollNumber,
        preallocatedFrameNumber: preallocatedFrameNumber,
        onHardwareCaptured: _isLatentMultiExposurePass(cur, mode)
            ? null
            : releaseShutter,
      );
      return;
    }

    if (_currentState.gpsTaggingMode == GpsTaggingMode.on && !kIsWeb) {
      unawaited(refreshGpsLocation());
    }
    final benchSize = FilmicBridgeService.simulatedBenchFrameSize(
      isLandscape: cur.isLandscape,
    );
    await _dispatchSyntheticCaptureMode(
      mode: mode,
      scene: cur.scenePreset,
      width: benchSize.width,
      height: benchSize.height,
      recipe: recipe,
      baseRecipe: baseRecipe,
      stockId: stockId,
      stockPreset: stockPreset,
      shutterInstant: shutterInstant,
      autoLoadedRollNumber: autoLoadedRollNumber,
      preallocatedFrameNumber: preallocatedFrameNumber,
      onInputSnapshotted: _isLatentMultiExposurePass(cur, mode)
          ? null
          : releaseShutter,
    );
  }

  void _abortStillCaptureAfterCountdown({
    required Object session,
    required int? preallocatedFrameNumber,
  }) {
    if (!identical(_session, session)) {
      return;
    }
    final abortedId = preallocatedFrameNumber != null
        ? _peekProvisionalFrameId(preallocatedFrameNumber)
        : null;
    if (abortedId != null) {
      _removeProvisionalCaptureOnErrorOrCancel(
        abortedId,
        frameNumber: preallocatedFrameNumber,
      );
    } else {
      _rollbackReservedExposureForFrame(preallocatedFrameNumber);
    }
    final latest = _stateForSessionOrNull(session);
    if (latest != null) {
      final shouldClearInFlight =
          abortedId == null || latest.inFlightCaptureFrameId == abortedId;
      if (latest.captureStatus is CaptureStatusInProgress ||
          (shouldClearInFlight && latest.inFlightCaptureFrameId != null)) {
        _setState(
          latest.copyWith(
            clearInFlightCaptureFrameId: shouldClearInFlight,
            captureStatus: latest.captureStatus is CaptureStatusInProgress
                ? const CaptureStatusIdle()
                : latest.captureStatus,
          ),
        );
      }
    }
  }

  void _handleStillCaptureException(
    Object err,
    int? preallocatedFrameNumber, {
    Object? session,
  }) {
    debugPrint('FilmicStudioController: triggerShutterCapture failed: $err');
    final activeState = session != null
        ? _stateForSessionOrNull(session)
        : _currentStateOrNull;
    if (activeState == null) {
      return;
    }
    final expectedInFlightId = preallocatedFrameNumber != null
        ? _peekProvisionalFrameId(preallocatedFrameNumber)
        : null;
    if (expectedInFlightId != null) {
      _removeProvisionalCaptureOnErrorOrCancel(
        expectedInFlightId,
        frameNumber: preallocatedFrameNumber,
      );
    } else {
      _rollbackReservedExposureForFrame(preallocatedFrameNumber);
    }
    final postRollback = session != null
        ? _stateForSessionOrNull(session)
        : _currentStateOrNull;
    if (postRollback == null) {
      return;
    }
    final sanitized = FilmicErrorSanitizer.sanitize(err);
    final shouldClearInFlight =
        expectedInFlightId == null ||
        postRollback.inFlightCaptureFrameId == expectedInFlightId;
    _setState(
      postRollback.copyWith(
        clearInFlightCaptureFrameId: shouldClearInFlight,
        captureStatus: CaptureStatusFailed(errorMessage: sanitized),
      ),
    );
  }

  int? _preallocateShutterFrameNumber({
    required bool shouldStartShutterAnimation,
  }) {
    if (!shouldStartShutterAnimation) {
      return null;
    }
    final frameNumber = _captureCounter;
    _captureCounter += 1;
    if (_rollRestoreGate != null) {
      _unshiftedPreRestoreNumbers.add(frameNumber);
    }
    return frameNumber;
  }

  void _releaseStillShutterLock() {
    _isCapturingStill = false;
    _syncBackgroundProcessingPauseState();
    _restoreGpuViewfinderAfterCapture();
    final pending = _lastLiveCameraFrame;
    if (pending != null && _session != null) {
      _developLiveFrame(pending);
    }
  }

  bool _isLatentMultiExposurePass(FilmicStudioState cur, CaptureMode mode) {
    final targetMultiExposureFrames = cur.multiExposureSession.targetFrames
        .clamp(_minMultiExposureTargetFrames, _maxMultiExposureTargetFrames);
    return mode == CaptureMode.multiExposure2x &&
        cur.multiExposureSession.latentFrames.length + 1 <
            targetMultiExposureFrames;
  }

  (FilmRecipe, FilmRecipe) _resolveShutterCaptureRecipes(
    FilmicStudioState cur, {
    int? reservedRollFrameNumber,
  }) {
    final baseRecipe =
        cur.activeRecipe.typedLogMode == SensorLogMode.linearScene
        ? cur.activeRecipe
        : _bridge.sanitize(
            cur.activeRecipe.copyWith(
              logMode: SensorLogMode.linearScene.toRust(),
            ),
          );
    final session = cur.filmRollSession;
    final recipe = session.phase == FilmRollPhase.active
        ? _bridge.sanitize(
            session.character.applyToRecipe(
              baseRecipe,
              frameNumberOneBased:
                  reservedRollFrameNumber ?? (session.exposuresTaken + 1),
            ),
          )
        : baseRecipe;
    return (baseRecipe, recipe);
  }

  void _beginShutterCaptureState({
    required FilmicStudioState cur,
    required FilmRollSession nextRollSession,
    required _ShutterInstant shutterInstant,
    required bool shouldStartShutterAnimation,
    required int? preallocatedFrameNumber,
  }) {
    final frameId = preallocatedFrameNumber != null
        ? formatRollFrameId(preallocatedFrameNumber)
        : null;
    final shouldSelectNew =
        shouldStartShutterAnimation && _shouldSelectNewlyQueuedItem(cur);
    _setState(
      cur.copyWith(
        filmRollSession: nextRollSession,
        showRewindRollPromptBanner: false,
        shutterReleaseSeq: shouldStartShutterAnimation
            ? cur.shutterReleaseSeq + 1
            : cur.shutterReleaseSeq,
        inFlightCaptureFrameId: frameId,
        inFlightCapturedAt: shouldStartShutterAnimation
            ? shutterInstant.instant.toUtc()
            : null,
        inFlightPreviewFrame: shouldStartShutterAnimation
            ? cur.liveFrame
            : null,
        clearInFlightCaptureFrameId: !shouldStartShutterAnimation,
        selectedRollItemId: shouldSelectNew ? frameId : null,
        clearSelectedVideoClipId: shouldSelectNew,
        captureStatus: const CaptureStatusInProgress(
          stageDescription: 'Capturing…',
        ),
      ),
    );
  }

  Future<bool> _runSelfTimerCountdownOrYield(
    FilmicStudioState cur, {
    required Object session,
    required int timerEpoch,
  }) async {
    if (cur.selfTimer != SelfTimerDuration.off) {
      for (var remaining = cur.selfTimer.seconds; remaining > 0; remaining--) {
        if (!identical(_session, session) || _selfTimerEpoch != timerEpoch) {
          return false;
        }
        final liveState = _stateForSessionOrNull(session);
        if (liveState == null) {
          return false;
        }
        _setState(
          liveState.copyWith(
            captureStatus: CaptureStatusInProgress(
              stageDescription: 'Timer ${remaining}s…',
            ),
          ),
        );
        unawaited(
          FilmicHapticService.instance.trigger(HapticPattern.dialDetent),
        );
        final tickCompleter = Completer<void>();
        _selfTimerTickCompleter = tickCompleter;
        _selfTimerTickTimer?.cancel();
        _selfTimerTickTimer = Timer(const Duration(seconds: 1), () {
          _selfTimerTickTimer = null;
          if (identical(_selfTimerTickCompleter, tickCompleter)) {
            _selfTimerTickCompleter = null;
          }
          if (!tickCompleter.isCompleted) {
            tickCompleter.complete();
          }
        });
        await tickCompleter.future;
        if (!identical(_session, session) || _selfTimerEpoch != timerEpoch) {
          return false;
        }
      }
      return true;
    }
    await Future<void>.delayed(Duration.zero);
    return identical(_session, session) && _selfTimerEpoch == timerEpoch;
  }

  void _restoreGpuViewfinderAfterCapture() {
    final cur = _currentStateOrNull;
    if (cur != null && cur.livePreviewSurface == LivePreviewSurface.gpuCanvas) {
      _applyGpuViewfinderView(cur);
    }
  }

  bool _failCaptureWithMessage(FilmicStudioState cur, String message) {
    _setState(
      cur.copyWith(captureStatus: CaptureStatusFailed(errorMessage: message)),
    );
    return true;
  }

  Future<bool> _handleVideoOrRollPreconditions(FilmicStudioState cur) async {
    final isOfflineWebOrDevice =
        cur.feedSourceMode == CameraFeedSourceMode.webOrDeviceCamera &&
        cur.liveCameraStatus is! LiveCameraStreaming;
    final isRecording =
        cur.recordingState is RecordingActive ||
        cur.recordingState is RecordingArming;
    if (cur.captureMode == CaptureMode.video ||
        (isRecording &&
            _cameraService.isRecordingVideo &&
            !_cameraService.supportsStillCaptureWhileRecording)) {
      if (!isRecording && isOfflineWebOrDevice) {
        return _failCaptureWithMessage(
          cur,
          StringConstants.liveCameraNotStreaming,
        );
      }
      unawaited(toggleVideoCapture());
      return true;
    }

    if (cur.filmRollSession.isRollFinished && cur.filmRollSession.noPeeking) {
      await notifyBlockedShutterTap();
      return true;
    }
    if (isOfflineWebOrDevice) {
      return _failCaptureWithMessage(
        cur,
        StringConstants.liveCameraNotStreaming,
      );
    }
    return false;
  }

  static String _prefixAutoLoadedRollSummary(
    int? autoLoadedRollNumber,
    String baseSummary,
  ) => autoLoadedRollNumber != null
      ? '${StorageConstants.autoLoadedNextRollPrefix}$autoLoadedRollNumber · $baseSummary'
      : baseSummary;

  CaptureFinishing _buildRedevelopFinishing(
    CapturedFrameRecord current,
    FilmRecipe effectiveRecipe,
  ) {
    final caps = _currentState.hardwareCapabilities;
    // When re-developing a stored DNG negative (or when offline / in Calibration Bench
    // without live camera hardware), pass TopLeft so the DNG's embedded TIFF Orientation
    // tag (written at capture time) is authoritative.
    final orientation = current.summary.hasNegative || !caps.hasCameraHardware
        ? TiffOrientation.normal.toRust
        : dngTiffOrientation(
            sensorOrientationDegrees: caps.sensorOrientation.degrees,
            lensFacing: _toRustLensFacing(caps.lensFacing),
            captureOrientation: current.captureOrientation,
          );
    final cropFactor = current.showFullNegative
        ? LayoutConstants.unscaledCropFactor
        : current.cropFactor;
    final aspect = current.showFullNegative
        ? AspectFrame.native
        : FilmicStudioState.aspectFrameForMask(
            effectiveRecipe.typedFramingMask,
          );
    return CaptureFinishing(
      framing: FramingSpec(cropFactor: cropFactor, aspect: aspect),
      orientation: orientation,
      output: _currentState.outputResolution,
      gps: current.gps,
    );
  }

  Future<DevelopedPhotoResult> _resolveRedevelopFuture(
    CapturedFrameRecord current,
    FilmRecipe effectiveRecipe,
    bool hasNegative,
    FilmStockId stockId, {
    double? ungradedBaselineCropFactor,
  }) {
    final effectiveCropFactor = current.showFullNegative
        ? LayoutConstants.unscaledCropFactor
        : current.cropFactor;
    final filePaths = _fileBackedCapturePaths[current.id];
    final cachedInputPath = filePaths?.dngPath ?? filePaths?.originalJpegPath;
    final hasCachedInputOnDisk =
        cachedInputPath != null &&
        _recipeIo.fileByteLength(cachedInputPath) > 0;

    final rollNegativePath = !hasCachedInputOnDisk && hasNegative
        ? _rollStore.describeFramePaths(current.id, hasNegative: true).dngPath
        : null;
    final hasRollNegativeOnDisk =
        rollNegativePath != null &&
        _recipeIo.fileByteLength(rollNegativePath) > 0;
    final scratchOutputPath = hasRollNegativeOnDisk
        ? _recipeIo.scratchFilePath(
            '${AppConstants.redevelopScratchFilePrefix}'
            '${AppConstants.safeFileStem(current.id)}_'
            '${DateTime.now().microsecondsSinceEpoch}.'
            '${current.photoFormat.extension}',
          )
        : null;

    final resolvedInputPath = hasCachedInputOnDisk
        ? cachedInputPath
        : (scratchOutputPath != null ? rollNegativePath : null);
    final resolvedOutputJpegPath = hasCachedInputOnDisk
        ? filePaths?.jpegPath
        : scratchOutputPath;

    if (resolvedInputPath != null && resolvedOutputJpegPath != null) {
      final finishing = _buildRedevelopFinishing(current, effectiveRecipe);
      final captureTimestamp = current.capturedAt != null
          ? FmcMediaNaming.captureTimestampFrom(
              current.capturedAt!,
              utcOffsetMinutes: current.utcOffsetMinutes,
            )
          : null;
      final developed =
          _developCaptureFileDelivered(
            inputPath: resolvedInputPath,
            outputPhotoPath: resolvedOutputJpegPath,
            recipe: effectiveRecipe,
            stockId: stockId,
            finishing: finishing,
            format: current.photoFormat,
            quality: _currentState.photoCompressionQuality,
            captureTimestamp: captureTimestamp,
          ).then((developedFile) async {
            final jpegBytes =
                await _recipeIo.tryReadBinaryFileAsync(
                  developedFile.outputJpegPath,
                ) ??
                developedFile.previewJpegBytes;
            return DevelopedPhotoResult(
              width: developedFile.manifest.width,
              height: developedFile.manifest.height,
              jpegBytes: jpegBytes,
              previewBmpBytes: developedFile.previewJpegBytes,
              ungradedBmpBytes: developedFile.ungradedPreviewJpegBytes,
              scopes: developedFile.manifest.scopes,
              executionBackend: developedFile.manifest.executionBackend,
              processingTimeMs: developedFile.manifest.processingTimeMs,
            );
          });
      if (scratchOutputPath == null) {
        return developed;
      }
      return developed.whenComplete(
        () => _recipeIo.deleteFileIfExists(scratchOutputPath),
      );
    }

    return _redevelopFromRollBlobs(
      current: current,
      effectiveRecipe: effectiveRecipe,
      hasNegative: hasNegative,
      stockId: stockId,
      effectiveCropFactor: effectiveCropFactor,
      ungradedBaselineCropFactor: ungradedBaselineCropFactor,
    );
  }

  Future<DevelopedPhotoResult> _redevelopFromRollBlobs({
    required CapturedFrameRecord current,
    required FilmRecipe effectiveRecipe,
    required bool hasNegative,
    required FilmStockId stockId,
    required double effectiveCropFactor,
    double? ungradedBaselineCropFactor,
  }) {
    final targetFormat = current.photoFormat.toRust;
    final targetQuality = _currentState.photoCompressionQuality;
    if (hasNegative) {
      return _rollStore.readNegative(current.id).then((dngBytes) {
        if (dngBytes == null || dngBytes.isEmpty) {
          throw StateError(
            'RAW negative for ${current.id} is missing from roll storage',
          );
        }
        return _captureWorker.developDngFileBytesCropped(
          dngBytes: dngBytes,
          recipe: effectiveRecipe,
          stockId: stockId,
          jpegQuality: targetQuality,
          cropFactor: effectiveCropFactor,
          format: targetFormat,
        );
      });
    }
    final baseCrop = ungradedBaselineCropFactor ?? current.cropFactor;
    final relativePreviewCrop = baseCrop > 0.0
        ? (effectiveCropFactor / baseCrop).clamp(
            LayoutConstants.unscaledCropFactor,
            LayoutConstants.maxEditCropFactor,
          )
        : LayoutConstants.unscaledCropFactor;
    return _rollStore.readOriginalJpeg(current.id).then((originalJpeg) {
      if (originalJpeg != null && originalJpeg.isNotEmpty) {
        return _captureWorker.developEncodedPhotoCropped(
          encodedBytes: originalJpeg,
          recipe: effectiveRecipe,
          stockId: stockId,
          jpegQuality: targetQuality,
          cropFactor: effectiveCropFactor,
          format: targetFormat,
        );
      }
      return _rollStore
          .readUngradedPreview(current.id)
          .then(
            (ungradedBytes) => _captureWorker.developEncodedPhotoCropped(
              encodedBytes: ungradedBytes,
              recipe: effectiveRecipe,
              stockId: stockId,
              jpegQuality: targetQuality,
              cropFactor: relativePreviewCrop,
              format: targetFormat,
            ),
          );
    });
  }

  /// Re-develops the currently selected capture in the Darkroom using the active [FilmRecipe].
  Future<void> redevelopSelectedCaptureWithActiveRecipe() {
    final targetId = _currentState.selectedCapture?.id;
    return targetId == null
        ? SynchronousFuture<void>(null)
        : redevelopCaptureById(targetId, useActiveRecipe: true);
  }

  /// Re-develops the selected capture using its own stored [recipeSnapshot]
  /// and [stockPreset], taking [showFullNegative] into account.
  Future<void> redevelopSelectedCapture() {
    final targetId = _currentState.selectedCapture?.id;
    return targetId == null
        ? SynchronousFuture<void>(null)
        : redevelopCaptureById(targetId);
  }

  /// Target-ID-bound re-development of [frameId] (`D-5`).
  Future<void> redevelopCaptureById(
    String frameId, {
    bool useActiveRecipe = false,
  }) {
    final target = _currentState.capturedRoll
        .where((r) => r.id == frameId)
        .firstOrNull;
    if (target == null) return SynchronousFuture<void>(null);
    final flushedEditDoc = useActiveRecipe
        ? _flushedActiveEditDocument()
        : null;
    return _redevelopCapture(
      captureId: target.id,
      recipe: useActiveRecipe
          ? _currentState.activeRecipe
          : target.recipeSnapshot,
      stock: useActiveRecipe
          ? _currentState.activeStockPreset
          : target.stockPreset,
      editDocumentOverride: flushedEditDoc,
      clearEditDocument: useActiveRecipe && flushedEditDoc == null,
    );
  }

  /// Re-develops capture [captureId] at full resolution with [recipe] and
  /// [stock], then writes the result back into the roll *by id* and persists it.
  Future<void> _redevelopCapture({
    required String captureId,
    required FilmRecipe recipe,
    required FilmStockPreset stock,
    FilmPushPullStop? pushPullStop,
    double? cropFactor,
    double? lensFocalMm,
    double? ungradedBaselineCropFactor,
    bool updateCustomLut = false,
    String? savedCubeLutId,
    double? customLutMixStrength,
    FrbPhotoEditDocument? editDocumentOverride,
    bool clearEditDocument = false,
  }) {
    final session = _session;
    final current = _currentState.capturedRoll
        .where((record) => record.id == captureId)
        .firstOrNull;
    if (session == null || current == null) {
      return SynchronousFuture<void>(null);
    }
    final linearRecipe = _sanitizeStillPhotoRecipe(recipe);
    final recordForDevelop = (cropFactor != null || lensFocalMm != null)
        ? current.copyWith(cropFactor: cropFactor, lensFocalMm: lensFocalMm)
        : current;
    void reportRedevelopError(Object err) {
      debugPrint(
        'FilmicStudioController: redevelop of $captureId failed: '
        '${err is CaptureError ? describeCaptureError(err) : err}',
      );
      final activeState = _stateForSessionOrNull(session);
      if (activeState == null) {
        return;
      }
      _setState(
        activeState.copyWith(
          captureStatus: CaptureStatusFailed(
            errorMessage: FilmicErrorSanitizer.sanitize(err.toString()),
          ),
        ),
      );
    }

    return Zone.root.run<Future<void>>(() {
      try {
        final hasNegative = recordForDevelop.summary.hasNegative;
        final effectiveRecipe = recordForDevelop.showFullNegative
            ? linearRecipe.copyWith(
                framingMask: FramingAspectRatio.openGate.toRust(),
              )
            : linearRecipe;
        var pipelineCompletedSync = false;
        Future<void>? trackedPipelineFuture;
        final fullPipelineFuture =
            _resolveRedevelopFuture(
                  recordForDevelop,
                  effectiveRecipe,
                  hasNegative,
                  stock.id,
                  ungradedBaselineCropFactor: ungradedBaselineCropFactor,
                )
                .then<void>(
                  (redeveloped) => _commitRedevelopedCapture(
                    session: session,
                    captureId: captureId,
                    recipe: linearRecipe,
                    stock: stock,
                    hasNegative: hasNegative,
                    redeveloped: redeveloped,
                    pushPullStop: pushPullStop,
                    cropFactor: cropFactor,
                    lensFocalMm: lensFocalMm,
                    updateCustomLut: updateCustomLut,
                    savedCubeLutId: savedCubeLutId,
                    customLutMixStrength: customLutMixStrength,
                    editDocumentOverride: editDocumentOverride,
                    clearEditDocument: clearEditDocument,
                    trackedFutureOf: () => trackedPipelineFuture,
                  ),
                  onError: (Object err, StackTrace _) =>
                      reportRedevelopError(err),
                )
                .whenComplete(() => pipelineCompletedSync = true);
        if (!pipelineCompletedSync) {
          trackedPipelineFuture = fullPipelineFuture;
          _trackInFlightCaptureFlush(captureId, fullPipelineFuture);
        }
        return fullPipelineFuture;
      } on Object catch (err) {
        reportRedevelopError(err);
        return SynchronousFuture<void>(null);
      }
    });
  }

  Future<void> _commitRedevelopedCapture({
    required Object session,
    required String captureId,
    required FilmRecipe recipe,
    required FilmStockPreset stock,
    required bool hasNegative,
    required DevelopedPhotoResult redeveloped,
    required Future<void>? Function() trackedFutureOf,
    FilmPushPullStop? pushPullStop,
    double? cropFactor,
    double? lensFocalMm,
    bool updateCustomLut = false,
    String? savedCubeLutId,
    double? customLutMixStrength,
    FrbPhotoEditDocument? editDocumentOverride,
    bool clearEditDocument = false,
  }) {
    final activeState = _stateForSessionOrNull(session);
    if (activeState == null) return SynchronousFuture<void>(null);
    final idx = activeState.capturedRoll.indexWhere(
      (record) => record.id == captureId,
    );
    if (idx < 0) return SynchronousFuture<void>(null);
    final latest = activeState.capturedRoll[idx];
    final updatedRecord = latest.copyWith(
      stockPreset: stock,
      recipeSnapshot: recipe,
      baseRecipeSnapshot: recipe,
      pushPullStop: pushPullStop ?? latest.pushPullStop,
      cropFactor: cropFactor ?? latest.cropFactor,
      lensFocalMm: lensFocalMm ?? latest.lensFocalMm,
      savedCubeLutId: updateCustomLut ? savedCubeLutId : null,
      clearSavedCubeLutId: updateCustomLut && savedCubeLutId == null,
      customLutMixStrength: updateCustomLut ? customLutMixStrength : null,
      clearCustomLutMixStrength:
          updateCustomLut && customLutMixStrength == null,
      editDocument: clearEditDocument ? null : editDocumentOverride,
      clearEditDocument: clearEditDocument,
      hasUnsavedEdits: true,
      isRawOnly: false,
      developed: DevelopedFrameSummary.of(
        redeveloped,
        fallbackNegativeSizeBytes: latest.summary.negativeSizeBytes,
      ),
    );
    final updatedRoll = List<CapturedFrameRecord>.of(activeState.capturedRoll)
      ..[idx] = updatedRecord;
    final keepInProgressStatus =
        _isCapturingStill ||
        activeState.inFlightCaptureFrameId != null ||
        activeState.captureStatus is CaptureStatusInProgress;
    _clearFramedPreviewCache();
    _setState(
      activeState.copyWith(
        capturedRoll: updatedRoll,
        captureStatus: keepInProgressStatus
            ? activeState.captureStatus
            : CaptureStatusSucceeded(
                summary:
                    'Re-developed $captureId (${hasNegative ? "16-bit DNG" : "RGB"}) with ${recipe.name} in ${redeveloped.processingTimeMs.toStringAsFixed(1)} ms',
                processingTimeMs: redeveloped.processingTimeMs,
              ),
      ),
    );
    return _persistCapture(
      updatedRecord,
      redeveloped,
      writeNegativeFile:
          redeveloped.dngBytes != null && redeveloped.dngBytes!.isNotEmpty,
      autoSaveToLibrary: false,
    ).then<void>((_) {
      if (_stateForSessionOrNull(session) == null) return null;
      final tracked = trackedFutureOf();
      if (tracked != null &&
          identical(_inFlightCaptureFlushes[captureId], tracked)) {
        _inFlightCaptureFlushes.remove(captureId);
      }
      return _syncRestampedPhotoMetadataOnDisk(captureId);
    });
  }
}
