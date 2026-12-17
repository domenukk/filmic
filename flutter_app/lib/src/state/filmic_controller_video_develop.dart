part of 'filmic_controller.dart';

final Expando<String> _latestGradedClipPathOnLogSource =
    Expando<String>('latestGradedClipPathOnLogSource');

final Expando<Map<String, VideoRollItem>> _inFlightVideoDevelopSnapshots =
    Expando<Map<String, VideoRollItem>>('inFlightVideoDevelopSnapshots');

/// Graded SDR file produced by developing one 10-bit Log clip (`S7b`).
typedef _GradedVideoOutput = ({
  String videoFilePath,
  VideoClipFileStatus fileStatus,
  Uint8List posterBmpBytes,
});

/// Convenience path & poster accessors on [VideoRollItem] (`S7` / `S7b` / `S16.2`).
extension VideoRollItemPathAccessors on VideoRollItem {
  /// File path alias for [videoFilePath].
  String get filePath => videoFilePath;

  /// Graded output clip path (`videoFilePath` on a developed SDR clip, or the
  /// most recent developed output path created from a 10-bit Log clip).
  String? get gradedClipPath =>
      is10BitLog ? _latestGradedClipPathOnLogSource[this] : videoFilePath;

  /// Poster frame BMP bytes alias for [posterBmpBytes].
  Uint8List get posterFrameBmp => posterBmpBytes;
}

/// Post-recording video clip development, inline playback, and 10-bit Log grading (`S7`, `S7b`).
extension FilmicStudioControllerVideoDevelopX on FilmicStudioController {
  static const Duration _developProgressPollInterval =
      Duration(milliseconds: 250);
  static const double _developProgressPersistStep = 0.05;
  static const double _developProgressUiEpsilon = 0.005;
  static const String _mp4ContainerExtension = 'mp4';
  static const int _maxEstimatedFps = 240;
  static const int _minEstimatedFrames = 2;
  static const int _maxEstimatedFrames = 1000000;
  static const double _millisPerSecond = 1000.0;

  String _encodeClipDevelopTimelineJson(
    VideoRollItem clip, {
    required FilmRecipe baseRecipe,
    bool includeClipTimeline = true,
  }) {
    final baseRecipeJson = _bridge.toJson(baseRecipe);
    if (!includeClipTimeline) {
      return baseRecipeJson;
    }
    final targetDurationMs = clip.effectiveTrimmedDuration.inMilliseconds;
    final estimatedFrames =
        ((targetDurationMs * clip.fps.clamp(1, _maxEstimatedFps)) /
                _millisPerSecond)
            .round()
            .clamp(_minEstimatedFrames, _maxEstimatedFrames);
    return encodeVideoDevelopRecipeJson(
      baseRecipeJson: baseRecipeJson,
      keyframes: clip.gradeKeyframes,
      totalFrames: estimatedFrames,
      encodeRecipe: _bridge.toJson,
      trimStartMs: clip.trimStartMs,
      trimEndMs: clip.trimEndMs,
      sourceDurationMs: clip.duration.inMilliseconds,
      playbackSpeed: clip.playbackSpeed,
      staticReframe: clip.reframe,
    );
  }

  /// Whether automatic background video development resume should wait until the
  /// user leaves the active live camera preview (viewfinder or live-camera Film
  /// Lab) so cold launch and live recipe grading avoid foreground service churn
  /// and Vulkan compute queue contention.
  bool _isLiveCameraViewfinderBlockingAutoVideoResumeFor(
    FilmicStudioState candidate,
  ) =>
      candidate.feedSourceMode == CameraFeedSourceMode.webOrDeviceCamera &&
      (candidate.activeWorkspace == WorkspaceTab.viewfinder ||
          (candidate.activeWorkspace == WorkspaceTab.filmLab &&
              !candidate.filmLabGradesSelectedPhoto));

  bool get _isLiveCameraViewfinderBlockingAutoVideoResume =>
      _isLiveCameraViewfinderBlockingAutoVideoResumeFor(_currentState);

  /// Reconciles any pending video clips whose deterministic developed output
  /// (`*_dev_<job>.mp4`) already finished on disk without launching redundant jobs.
  Future<int> reconcileCompletedVideoDevelopmentsOnDisk() {
    final existing = _inFlightReconcileCompletedVideos;
    if (existing != null) {
      return existing;
    }
    late final Future<int> future;
    future = _reconcileCompletedVideoDevelopmentsOnDiskImpl(_session)
        .whenComplete(() {
      if (identical(_inFlightReconcileCompletedVideos, future)) {
        _inFlightReconcileCompletedVideos = null;
      }
    });
    _inFlightReconcileCompletedVideos = future;
    return future;
  }

  Future<int> _reconcileCompletedVideoDevelopmentsOnDiskImpl(
    Object? session,
  ) async {
    if (session == null || !identical(_session, session)) {
      return 0;
    }
    var reconciledCount = 0;
    final candidates = <VideoRollItem>[
      for (final clip in _currentState.capturedVideoClips)
        if (clip.fileStatus == VideoClipFileStatus.recorded &&
            clip.developedVideoPath == null &&
            clip.pendingDevelopJobId != null &&
            !_activeVideoDevelopClipIds.contains(clip.id))
          clip,
    ];
    for (final clip in candidates) {
      if (!identical(_session, session)) {
        return reconciledCount;
      }
      final jobId = clip.pendingDevelopJobId;
      if (jobId == null || jobId.isEmpty) {
        continue;
      }
      final candidatePath = _developedClipPath(clip.videoFilePath, jobId);
      bool completedOnDisk = false;
      try {
        completedOnDisk =
            await _cameraService.hasCompletedVideoFile(candidatePath);
      } on Object catch (err) {
        debugPrint(
          'FilmicStudioController: completed video check failed for ${clip.id}: $err',
        );
      }
      if (!completedOnDisk || !identical(_session, session)) {
        continue;
      }
      final shouldAutoSave =
          !kIsWeb && !_currentState.filmRollSession.arePreviewsHidden;
      _updateVideoClip(
        clip.id,
        (c) => c.developedVideoPath == null
            ? c.copyWith(
                developedVideoPath: candidatePath,
                pendingLibraryAutoSave: shouldAutoSave &&
                    (!c.isSavedToLibrary || c.hasUnsavedEdits),
                clearPendingDevelopJobId: true,
                clearDevelopProgress: true,
                clearDevelopError: true,
              )
            : c,
        persistToDisk: true,
      );
      reconciledCount += 1;
    }
    if (identical(_session, session)) {
      await _resumePendingVideoLibraryAutoSaves(session);
    }
    return reconciledCount;
  }

  /// Resumes any recorded video clips whose background development has not yet completed (`S7`, `S7b`).
  Future<int> resumePendingVideoDevelopments() {
    final existing = _inFlightResumePendingVideos;
    if (existing != null) {
      return existing;
    }
    late final Future<int> future;
    future = _resumePendingVideoDevelopmentsImpl(_session).whenComplete(() {
      if (identical(_inFlightResumePendingVideos, future)) {
        _inFlightResumePendingVideos = null;
      }
    });
    _inFlightResumePendingVideos = future;
    return future;
  }

  Future<int> _resumePendingVideoDevelopmentsImpl(Object? session) async {
    if (session == null || !identical(_session, session)) {
      return 0;
    }
    if (!_cameraService.supportsVideoDevelop) {
      _clearStaleVideoDevelopJobs();
      return 0;
    }
    await reconcileCompletedVideoDevelopmentsOnDisk();
    if (!identical(_session, session)) {
      return 0;
    }
    final pendingClips = <VideoRollItem>[
      for (final clip in _currentState.capturedVideoClips)
        if (clip.fileStatus == VideoClipFileStatus.recorded &&
            clip.developedVideoPath == null &&
            clip.developedFromLogClipId == null &&
            !_activeVideoDevelopClipIds.contains(clip.id))
          clip,
    ];
    var resumedCount = 0;
    for (final clip in pendingClips) {
      if (!identical(_session, session)) {
        break;
      }
      final ok = await developVideoClip(
        clip.id,
        resumeJobId: clip.pendingDevelopJobId,
      );
      if (ok) {
        resumedCount += 1;
      }
    }
    return resumedCount;
  }

  bool get _shouldDeferVideoDevelopment =>
      _isCapturingStill ||
      _currentState.isRecordingVideo ||
      _captureQueue.hasActiveOrPendingWork ||
      _activeVideoDevelopClipIds.isNotEmpty;

  void _drainQueuedVideoDevelopments() {
    if (_session == null ||
        _shouldDeferVideoDevelopment ||
        _queuedVideoDevelopJobs.isEmpty) {
      return;
    }
    final firstKey = _queuedVideoDevelopJobs.keys.first;
    final entry = _queuedVideoDevelopJobs.remove(firstKey);
    if (entry == null) {
      return;
    }
    unawaited(
      developVideoClip(firstKey, resumeJobId: entry.resumeJobId).then(
        (ok) {
          if (!entry.completer.isCompleted) {
            entry.completer.complete(ok);
          }
        },
        onError: (Object err, StackTrace st) {
          debugPrint(
            'FilmicStudioController: queued video develop for $firstKey failed: $err\n$st',
          );
          if (!entry.completer.isCompleted) {
            entry.completer.complete(false);
          }
        },
      ),
    );
  }

  Map<String, VideoRollItem> get _activeDevelopLookByClipId =>
      _inFlightVideoDevelopSnapshots[this] ??= <String, VideoRollItem>{};

  bool _videoLookMatchesSnapshot(
    VideoRollItem current,
    VideoRollItem snapshot,
  ) =>
      !_computeVideoHasUnsavedEdits(
        current,
        snapshot,
        includeBaselineFlag: false,
      );

  /// Develops clip [clipId]'s negative into a graded positive with the recipe and stock it
  /// was recorded with, in the background (`S7`, `S7b`). Progress is mirrored into
  /// [VideoRollItem.developProgress]; the negative is kept, and a previous positive is
  /// replaced. Returns whether a positive was written.
  Future<bool> developVideoClip(
    String clipId, {
    String? resumeJobId,
  }) async {
    final session = _session;
    var clip = _findVideoClip(clipId);
    if (session == null ||
        clip == null ||
        clip.fileStatus != VideoClipFileStatus.recorded ||
        !_cameraService.supportsVideoDevelop) {
      return false;
    }
    if (_activeVideoDevelopClipIds.contains(clipId)) {
      final inFlightSnapshot = _activeDevelopLookByClipId[clipId];
      if (resumeJobId != null ||
          (inFlightSnapshot != null &&
              _videoLookMatchesSnapshot(clip, inFlightSnapshot))) {
        return false;
      }
      await cancelVideoDevelop(clipId);
      if (!identical(_session, session)) {
        return false;
      }
      clip = _findVideoClip(clipId);
      if (clip == null || clip.fileStatus != VideoClipFileStatus.recorded) {
        return false;
      }
    }
    final jobId = resumeJobId ??
        clip.pendingDevelopJobId ??
        '${clip.id}-${DateTime.now().microsecondsSinceEpoch}';
    final initialProgress =
        resumeJobId != null ? (clip.developProgress ?? 0.0) : 0.0;
    if (_shouldDeferVideoDevelopment) {
      return _enqueueDeferredVideoDevelopment(
        clipId: clipId,
        jobId: jobId,
        initialProgress: initialProgress,
      );
    }
    return _executeActiveVideoClipDevelop(
      session: session,
      clip: clip,
      jobId: jobId,
      initialProgress: initialProgress,
    );
  }

  Future<bool> _enqueueDeferredVideoDevelopment({
    required String clipId,
    required String jobId,
    required double initialProgress,
  }) {
    final existingQueued = _queuedVideoDevelopJobs[clipId];
    if (existingQueued != null) {
      return existingQueued.completer.future;
    }
    final completer = Completer<bool>();
    _queuedVideoDevelopJobs[clipId] = (
      resumeJobId: jobId,
      completer: completer,
    );
    _updateVideoClip(
      clipId,
      (c) => c.copyWith(
        pendingDevelopJobId: jobId,
        developProgress: initialProgress,
        clearDevelopError: true,
      ),
      persistToDisk: true,
    );
    return completer.future;
  }

  Future<bool> _executeActiveVideoClipDevelop({
    required Object session,
    required VideoRollItem clip,
    required String jobId,
    required double initialProgress,
  }) async {
    final clipId = clip.id;
    _activeVideoDevelopClipIds.add(clipId);
    _activeDevelopLookByClipId[clipId] = clip;
    final outputPath = _developedClipPath(clip.videoFilePath, jobId);
    bool isCurrent() =>
        identical(_session, session) &&
        _findVideoClip(clipId)?.pendingDevelopJobId == jobId;
    final shouldAutoSave =
        !kIsWeb && !_currentState.filmRollSession.arePreviewsHidden;
    _updateVideoClip(
      clipId,
      (c) => c.copyWith(
        pendingDevelopJobId: jobId,
        developProgress: initialProgress,
        pendingLibraryAutoSave: shouldAutoSave,
        clearDevelopError: true,
      ),
      persistToDisk: true,
    );
    final poll = _startVideoDevelopProgressTimer(
      clipId: clipId,
      jobId: jobId,
      initialProgress: initialProgress,
      isCurrent: isCurrent,
    );
    try {
      final encodedRecipeJson = _encodeClipDevelopTimelineJson(
        clip,
        baseRecipe: clip.recipeSnapshot,
      );
      final developed = await _cameraService.developVideoClip(
        jobId: jobId,
        sourcePath: clip.videoFilePath,
        outputPath: outputPath,
        recipeJson: encodedRecipeJson,
        stockName: clip.stockId.name,
        logSource: clip.is10BitLog ? clip.logSource : HardwareLogSource.none,
      );
      debugPrint(
        'FilmicStudioController: developed ${clip.id}: ${developed.frames} '
        'frames in ${developed.elapsed.inMilliseconds} ms',
      );
      if (isCurrent()) {
        _applyCompletedVideoDevelopment(
          clipId,
          developed,
          jobSnapshot: clip,
        );
      }
      return true;
    } on Object catch (err) {
      debugPrint('FilmicStudioController: developing ${clip.id} failed: $err');
      if (outputPath != clip.videoFilePath) {
        unawaited(_deleteFileQuietly(outputPath));
      }
      if (isCurrent()) {
        _updateVideoClip(
          clipId,
          (c) => c.copyWith(
            clearDevelopProgress: true,
            developError: FilmicErrorSanitizer.sanitize(err),
          ),
          persistToDisk: true,
        );
      }
      return false;
    } finally {
      poll.cancel();
      if (identical(_activeDevelopLookByClipId[clipId], clip)) {
        _activeDevelopLookByClipId.remove(clipId);
        _activeVideoDevelopClipIds.remove(clipId);
      }
      _drainQueuedVideoDevelopments();
    }
  }

  void _applyCompletedVideoDevelopment(
    String clipId,
    DevelopedVideoClip developed, {
    required VideoRollItem jobSnapshot,
  }) {
    final existingClip = _findVideoClip(clipId);
    final previous = existingClip?.developedVideoPath;
    final activelyEditingThisClip = _currentState.filmLabGradesSelectedPhoto &&
        _currentState.selectedVideoClip?.id == clipId;
    final lookChangedWhileDeveloping = existingClip != null &&
        !_videoLookMatchesSnapshot(existingClip, jobSnapshot);
    if (lookChangedWhileDeveloping) {
      if (developed.videoFilePath != previous &&
          !_isVideoDevelopedPathReferenced(developed.videoFilePath)) {
        unawaited(_deleteFileQuietly(developed.videoFilePath));
      }
      _updateVideoClip(
        clipId,
        (c) => c.copyWith(
          hasUnsavedEdits: true,
          pendingLibraryAutoSave: false,
          clearPendingDevelopJobId: true,
          clearDevelopProgress: true,
          clearDevelopError: true,
        ),
        persistToDisk: true,
      );
      if (!activelyEditingThisClip) {
        unawaited(Future<void>.microtask(() => developVideoClip(clipId)));
      }
      return;
    }
    final shouldAutoSave =
        !kIsWeb && !_currentState.filmRollSession.arePreviewsHidden;
    _updateVideoClip(
      clipId,
      (c) => c.copyWith(
        developedVideoPath: developed.videoFilePath,
        posterBmpBytes: activelyEditingThisClip
            ? c.posterBmpBytes
            : (developed.posterBmpBytes ?? c.posterBmpBytes),
        rawLogPosterBmpBytes: c.rawLogPosterBmpBytes ??
            (c.is10BitLog &&
                    c.developedVideoPath == null &&
                    c.posterBmpBytes.isNotEmpty
                ? c.posterBmpBytes
                : null),
        pendingLibraryAutoSave: shouldAutoSave,
        clearPendingDevelopJobId: true,
        clearDevelopProgress: true,
        clearDevelopError: true,
      ),
      persistToDisk: true,
    );
    if (previous != null &&
        previous != developed.videoFilePath &&
        !_isVideoDevelopedPathReferenced(previous)) {
      unawaited(_deleteFileQuietly(previous));
    }
    final updatedClip = _findVideoClip(clipId);
    if (kIsWeb && developed.videoFilePath.startsWith('blob:')) {
      final shouldWebAutoDownload = previous == null &&
          updatedClip != null &&
          !updatedClip.hasUnsavedEdits &&
          _currentStateOrNull?.webAutoDownloadCaptures == true;
      unawaited(() async {
        try {
          await _recipeIo.persistWebVideoClip(
            clipId: webDevelopedVideoStorageKey(clipId),
            blobUrl: developed.videoFilePath,
          );
        } on Object catch (err, st) {
          debugPrint(
            '[FilmicStudioController] Web developed clip persistence note ($clipId): $err\n$st',
          );
        }
        final current = _currentStateOrNull;
        if (shouldWebAutoDownload &&
            current != null &&
            current.capturedVideoClips.any((c) => c.id == clipId)) {
          await exportVideoClipById(clipId);
        }
      }());
    }
    if (updatedClip != null &&
        !_currentState.filmRollSession.arePreviewsHidden) {
      unawaited(
        _autoSaveVideoClipToSystemLibrary(
          updatedClip,
          filePathOverride: developed.videoFilePath,
        ),
      );
    }
  }

  /// Cancels an in-flight or pending background development job for [clipId] (`S7`, `S7b`).
  Future<bool> cancelVideoDevelop(String clipId) async {
    final clip = _findVideoClip(clipId);
    final jobId = clip?.pendingDevelopJobId;
    final queued = _queuedVideoDevelopJobs.remove(clipId);
    if (queued != null && !queued.completer.isCompleted) {
      queued.completer.complete(false);
    }
    _activeDevelopLookByClipId.remove(clipId);
    _activeVideoDevelopClipIds.remove(clipId);
    if (clip != null && (jobId != null || clip.developProgress != null)) {
      _updateVideoClip(
        clipId,
        (c) => c.copyWith(
          clearPendingDevelopJobId: true,
          clearDevelopProgress: true,
          clearDevelopError: true,
        ),
        persistToDisk: true,
      );
    }
    if (queued != null) {
      return true;
    }
    if (jobId == null) {
      return false;
    }
    try {
      await _cameraService.cancelVideoDevelop(jobId);
      return true;
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: cancelVideoDevelop($jobId) failed: $err',
      );
      return false;
    }
  }

  Timer _startVideoDevelopProgressTimer({
    required String clipId,
    required String jobId,
    required double initialProgress,
    required bool Function() isCurrent,
  }) {
    var lastPersistedProgress = initialProgress;
    return Timer.periodic(_developProgressPollInterval, (timer) async {
      if (!isCurrent()) {
        timer.cancel();
        return;
      }
      double? progress;
      try {
        progress = await _cameraService.videoDevelopProgress(jobId);
      } on Object catch (err) {
        debugPrint(
          'FilmicStudioController: videoDevelopProgress($jobId) poll failed: $err',
        );
        return;
      }
      if (!isCurrent()) {
        timer.cancel();
        return;
      }
      if (progress != null) {
        final shouldPersist = !kIsWeb &&
            (progress - lastPersistedProgress) >= _developProgressPersistStep;
        if (shouldPersist) {
          lastPersistedProgress = progress;
        }
        _updateVideoClip(
          clipId,
          (c) {
            if (!c.isDeveloping) {
              return c;
            }
            final current = c.developProgress;
            final nextProgress = math.max(current ?? 0.0, progress!);
            if (current != null &&
                !shouldPersist &&
                (nextProgress - current).abs() < _developProgressUiEpsilon) {
              return c;
            }
            return c.copyWith(developProgress: nextProgress);
          },
          persistToDisk: shouldPersist,
        );
      }
    });
  }

  /// Resolves the universal output video container extension (`mp4` across all
  /// mobile, desktop, and web platforms).
  static String developedVideoContainerExtension({
    HostCameraPlatform? platformOverride,
  }) =>
      _mp4ContainerExtension;

  /// `<negative stem>_dev_<job>.<mp4|mov>` next to the negative, so a re-develop
  /// never overwrites the clip that is currently playing.
  static String developedClipPathForPlatform(
    String negativePath,
    String jobId, {
    HostCameraPlatform? platformOverride,
  }) {
    final dot = negativePath.lastIndexOf('.');
    final slash = negativePath.lastIndexOf('/');
    final stem = dot > slash ? negativePath.substring(0, dot) : negativePath;
    final job = jobId.substring(jobId.lastIndexOf('-') + 1);
    final ext = developedVideoContainerExtension(
      platformOverride: platformOverride,
    );
    return '${stem}_dev_$job.$ext';
  }

  static String _developedClipPath(String negativePath, String jobId) =>
      developedClipPathForPlatform(negativePath, jobId);

  VideoRollItem? _findVideoClip(String clipId) {
    for (final candidate in _currentState.capturedVideoClips) {
      if (candidate.id == clipId) {
        return candidate;
      }
    }
    return null;
  }

  /// Hosts without video develop can never finish a persisted develop job (e.g.
  /// a roll copied from a phone); clear it so no spinner waits forever.
  void _clearStaleVideoDevelopJobs() {
    for (final clip in _currentState.capturedVideoClips) {
      if (clip.developProgress != null || clip.pendingDevelopJobId != null) {
        _updateVideoClip(
          clip.id,
          (c) => c.copyWith(
            clearDevelopProgress: true,
            clearPendingDevelopJobId: true,
          ),
          persistToDisk: true,
        );
      }
    }
  }

  void _updateVideoClip(
    String clipId,
    VideoRollItem Function(VideoRollItem clip) update, {
    bool persistToDisk = false,
  }) {
    var changed = false;
    final clips = <VideoRollItem>[
      for (final clip in _currentState.capturedVideoClips)
        if (clip.id == clipId)
          () {
            final updated = update(clip);
            if (!identical(updated, clip) && updated != clip) {
              changed = true;
            }
            return updated;
          }()
        else
          clip,
    ];
    if (changed) {
      _setState(_currentState.copyWith(capturedVideoClips: clips));
      if (persistToDisk) {
        unawaited(_rollStore.persistVideoRoll(clips));
      }
    } else if (persistToDisk) {
      unawaited(_rollStore.persistVideoRoll(_currentState.capturedVideoClips));
    }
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
    String? clipId,
    FilmStockId? targetStockId,
  }) async {
    final sourceClip = _findLogVideoClip(clipId);
    if (sourceClip == null) {
      return null;
    }

    final effectiveStockId = targetStockId ?? _currentState.activeStockId;
    final effectiveRecipe = targetStockId != null
        ? _bridge.sanitize(_bridge.presetForStock(targetStockId).recipe)
        : _currentState.activeRecipe;

    final resolvedLogSource = _resolveEffectiveLogSource(
      sourceClip.logSource,
      sourceClip.logSourceLabel,
    );
    final gradedPoster = await _tryDevelopLogPosterFrame(
      sourceClip: sourceClip,
      effectiveRecipe: effectiveRecipe,
      resolvedLogSource: resolvedLogSource,
      effectiveStockId: effectiveStockId,
    );
    if (gradedPoster == null || _session == null) {
      return null;
    }

    final devIndex = _captureCounter;
    _captureCounter += 1;
    final developedClipId = '${sourceClip.id}-DEV-$devIndex';
    final targetGradedPath =
        _gradedClipTargetPath(sourceClip, effectiveStockId, devIndex);
    final capturedAt = _clockNow().toUtc().add(const Duration(milliseconds: 1));
    final provisionalClip = VideoRollItem(
      id: developedClipId,
      capturedAt: capturedAt,
      videoFilePath: targetGradedPath,
      fileStatus: VideoClipFileStatus.placeholder,
      posterBmpBytes: gradedPoster,
      width: sourceClip.width,
      height: sourceClip.height,
      fps: sourceClip.fps,
      duration: sourceClip.duration,
      droppedFrames: sourceClip.droppedFrames,
      orientationDegrees: sourceClip.orientationDegrees,
      is10BitLog: false,
      logSource: HardwareLogSource.none,
      logSourceLabel: sourceClip.logSourceLabel,
      stockId: effectiveStockId,
      recipeSnapshot: effectiveRecipe,
      developedFromLogClipId: sourceClip.id,
      developProgress: 0.0,
    );
    final shouldSelectUpfront = _shouldSelectNewlyQueuedItem(
      _currentState,
      explicitForegroundAction: true,
    );
    _setState(
      _currentState.copyWith(
        capturedVideoClips: <VideoRollItem>[
          provisionalClip,
          ..._currentState.capturedVideoClips,
        ],
        selectedRollItemId: shouldSelectUpfront ? developedClipId : null,
        selectedVideoClipId: shouldSelectUpfront
            ? developedClipId
            : _currentState.selectedVideoClipId,
        clearInspectedDngMetadata: shouldSelectUpfront,
      ),
    );

    final _GradedVideoOutput graded;
    try {
      graded = await _developGradedVideoFile(
        sourceClip: sourceClip,
        effectiveRecipe: effectiveRecipe,
        effectiveStockId: effectiveStockId,
        resolvedLogSource: resolvedLogSource,
        targetGradedPath: targetGradedPath,
        gradedPoster: gradedPoster,
        includeClipTimeline: targetStockId == null,
      );
    } on Object {
      if (_session != null) {
        final cleaned = _currentState.capturedVideoClips
            .where((c) => c.id != developedClipId)
            .toList(growable: false);
        _setState(_currentState.copyWith(capturedVideoClips: cleaned));
      }
      rethrow;
    }

    if (_session == null ||
        _cancelledOrTrashedFrameIds.contains(developedClipId) ||
        !_currentState.capturedVideoClips.any((c) => c.id == developedClipId)) {
      if (graded.fileStatus == VideoClipFileStatus.recorded &&
          graded.videoFilePath.isNotEmpty) {
        await _deleteFileQuietly(graded.videoFilePath);
      }
      return null;
    }

    _latestGradedClipPathOnLogSource[sourceClip] = graded.videoFilePath;

    final gradedFrameSequence = await _developLogFrameSequence(
      sourceClip: sourceClip,
      effectiveRecipe: effectiveRecipe,
      gradedPoster: graded.posterBmpBytes,
      effectiveStockId: effectiveStockId,
    );
    if (_session == null) {
      return null;
    }

    final developedClip = VideoRollItem(
      id: developedClipId,
      capturedAt: capturedAt,
      videoFilePath: graded.videoFilePath,
      fileStatus: graded.fileStatus,
      posterBmpBytes: graded.posterBmpBytes,
      width: sourceClip.width,
      height: sourceClip.height,
      fps: sourceClip.fps,
      duration: sourceClip.duration,
      droppedFrames: sourceClip.droppedFrames,
      orientationDegrees: sourceClip.orientationDegrees,
      is10BitLog: false,
      logSource: HardwareLogSource.none,
      logSourceLabel: sourceClip.logSourceLabel,
      stockId: effectiveStockId,
      recipeSnapshot: effectiveRecipe,
      developedFromLogClipId: sourceClip.id,
      recordedFrameBmps: gradedFrameSequence,
      pendingLibraryAutoSave:
          graded.fileStatus == VideoClipFileStatus.recorded &&
              !kIsWeb &&
              !_currentState.filmRollSession.arePreviewsHidden,
      trimStartMs: targetStockId == null ? sourceClip.trimStartMs : null,
      trimEndMs: targetStockId == null ? sourceClip.trimEndMs : null,
      playbackSpeed: targetStockId == null
          ? sourceClip.playbackSpeed
          : VideoPlaybackSpeedPreset.defaultSpeed,
      cropZoom: targetStockId == null
          ? sourceClip.cropZoom
          : VideoFrameReframe.minZoom,
      panX: targetStockId == null ? sourceClip.panX : 0.0,
      panY: targetStockId == null ? sourceClip.panY : 0.0,
      gradeKeyframes: targetStockId == null
          ? sourceClip.gradeKeyframes
          : const <VideoGradeKeyframe>[],
    );

    final latest = _currentState;
    final existingIdx =
        latest.capturedVideoClips.indexWhere((c) => c.id == developedClipId);
    final updatedClips = pruneVideoRollRecordedFrameBmps(
      existingIdx >= 0
          ? (List<VideoRollItem>.of(latest.capturedVideoClips)
            ..[existingIdx] = developedClip)
          : <VideoRollItem>[developedClip, ...latest.capturedVideoClips],
      pinnedClipId: developedClipId,
    );
    final keepSelectedOnDeveloped =
        latest.selectedRollItemId == developedClipId;
    _setState(
      latest.copyWith(
        capturedVideoClips: updatedClips,
        selectedRollItemId: keepSelectedOnDeveloped ? developedClipId : null,
        selectedVideoClipId: keepSelectedOnDeveloped
            ? developedClipId
            : latest.selectedVideoClipId,
      ),
    );
    unawaited(_rollStore.persistVideoRoll(updatedClips));
    if (developedClip.fileStatus == VideoClipFileStatus.recorded &&
        !_currentState.filmRollSession.arePreviewsHidden) {
      unawaited(_autoSaveVideoClipToSystemLibrary(developedClip));
    }
    return developedClip;
  }

  Future<List<Uint8List>> _developLogFrameSequence({
    required VideoRollItem sourceClip,
    required FilmRecipe effectiveRecipe,
    required Uint8List gradedPoster,
    FilmStockId? effectiveStockId,
  }) async {
    List<Uint8List> fallbackFrames({required bool preferRecorded}) =>
        gradedPoster.isNotEmpty
            ? <Uint8List>[gradedPoster]
            : (preferRecorded
                ? sourceClip.recordedFrameBmps
                : const <Uint8List>[]);
    final rawBmps = sourceClip.recordedFrameBmps;
    if (rawBmps.isEmpty) {
      return fallbackFrames(preferRecorded: false);
    }
    final task = _buildDevelopLogFrameSequenceTask(
      recordedFrameBmps: List<Uint8List>.of(rawBmps, growable: false),
      fallbackWidth: sourceClip.width,
      fallbackHeight: sourceClip.height,
      recipe: effectiveRecipe,
      stockId: effectiveStockId,
    );
    try {
      final encoded = _captureWorker.runsSynchronouslyInTests ||
              isNativeRustOffloadSynchronous
          ? task()
          : await runNativeRustOffload(task, interactive: false);
      if (encoded.isNotEmpty) {
        return encoded;
      }
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: log frame sequence grading fallback: $err',
      );
    }
    return fallbackFrames(preferRecorded: true);
  }

  /// Grades the Log poster frame off the UI thread (or synchronously in tests),
  /// recording a failed capture status and returning `null` when grading throws.
  Future<Uint8List?> _tryDevelopLogPosterFrame({
    required VideoRollItem sourceClip,
    required FilmRecipe effectiveRecipe,
    required HardwareLogSource resolvedLogSource,
    required FilmStockId effectiveStockId,
  }) async {
    final poster = sourceClip.posterBmpBytes;
    if (poster.isEmpty) {
      return Uint8List(0);
    }
    final task = _buildDevelopLogPosterTask(
      sourcePosterBmp: poster,
      recipe: effectiveRecipe,
      source: resolvedLogSource,
      stockId: effectiveStockId,
    );
    try {
      return _captureWorker.runsSynchronouslyInTests ||
              isNativeRustOffloadSynchronous
          ? task()
          : await runNativeRustOffload(task, interactive: false);
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: log video frame grading failed for ${sourceClip.id}: $err',
      );
      if (_session != null) {
        _setState(
          _currentState.copyWith(
            captureStatus: CaptureStatusFailed(
              errorMessage: 'Failed to develop Log clip: $err',
            ),
          ),
        );
      }
      return null;
    }
  }

  /// Output path of the [devIndex]-th graded development of [sourceClip].
  static String _gradedClipTargetPath(
    VideoRollItem sourceClip,
    FilmStockId effectiveStockId,
    int devIndex,
  ) {
    final baseStem = sourceClip.videoFilePath.endsWith('.mp4')
        ? sourceClip.videoFilePath.substring(
            0,
            sourceClip.videoFilePath.length - 4,
          )
        : sourceClip.videoFilePath;
    return '${baseStem}_graded_${effectiveStockId.name}_$devIndex.mp4';
  }

  /// Asks the camera service to write the graded SDR file. The result keeps
  /// [sourceClip]'s file status, so a bench placeholder never turns into a
  /// shareable recording; on failure it falls back to a placeholder at
  /// [targetGradedPath].
  Future<_GradedVideoOutput> _developGradedVideoFile({
    required VideoRollItem sourceClip,
    required FilmRecipe effectiveRecipe,
    required FilmStockId effectiveStockId,
    required HardwareLogSource resolvedLogSource,
    required String targetGradedPath,
    required Uint8List gradedPoster,
    required bool includeClipTimeline,
  }) async {
    try {
      final encodedRecipeJson = _encodeClipDevelopTimelineJson(
        sourceClip,
        baseRecipe: effectiveRecipe,
        includeClipTimeline: includeClipTimeline,
      );
      final serviceDeveloped = await _cameraService.developLogVideoClip(
        sourceClip: RecordedVideoClip(
          videoFilePath: sourceClip.videoFilePath,
          xmpSidecarPath: sourceClip.xmpSidecarPath,
          posterBmpBytes: sourceClip.posterBmpBytes,
          width: sourceClip.width,
          height: sourceClip.height,
          fps: sourceClip.fps,
          durationMs: sourceClip.duration.inMilliseconds,
          droppedFrames: sourceClip.droppedFrames,
          orientationDegrees: sourceClip.orientationDegrees,
          is10BitLog: true,
          logSource: resolvedLogSource,
        ),
        recipeJson: encodedRecipeJson,
        outputDirectoryPath: targetGradedPath,
        stockId: effectiveStockId.name,
      );
      final wroteFile = serviceDeveloped.videoFilePath.isNotEmpty;
      return (
        videoFilePath:
            wroteFile ? serviceDeveloped.videoFilePath : targetGradedPath,
        fileStatus:
            wroteFile ? sourceClip.fileStatus : VideoClipFileStatus.placeholder,
        posterBmpBytes: gradedPoster.isEmpty
            ? serviceDeveloped.posterBmpBytes
            : gradedPoster,
      );
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: hardware/io developLogVideoClip fallback for ${sourceClip.id}: $err',
      );
      return (
        videoFilePath: targetGradedPath,
        fileStatus: VideoClipFileStatus.placeholder,
        posterBmpBytes: gradedPoster,
      );
    }
  }
}
