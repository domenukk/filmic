part of 'filmic_controller.dart';

const String _pendingVideoRecoveryBatchFlushKey = '__pending_video_recovery__';
const String _recoveredVideoClipIdPrefix = 'VID-';
const int _recoveredVideoClipIdPadWidth = 4;
const String _recoveredVideoClipIdPadChar = '0';

/// Crash-safe mid-recording video WAL persistence, cold-boot interrupted clip
/// adoption, and guaranteed post-kill system-library video auto-save for
/// [FilmicStudioController] (`S92.10`).
extension FilmicStudioControllerVideoRecoveryX on FilmicStudioController {
  static String _normalizeVideoComparisonPath(String path) {
    var normalized = normalizeStoragePathSeparators(path.trim());
    while (normalized.length > 1 &&
        normalized.endsWith(StorageConstants.rollKeySeparator)) {
      normalized = normalized.substring(0, normalized.length - 1);
    }
    return normalized;
  }

  bool _isVideoPathReferencedInRoll(String normalizedPath) {
    if (normalizedPath.isEmpty) {
      return false;
    }
    final cur = _currentStateOrNull;
    if (cur == null) {
      return false;
    }
    final allClips = <VideoRollItem>[
      ...cur.capturedVideoClips,
      ...cur.trashedVideoClips,
    ];
    for (final clip in allClips) {
      if (clip.videoFilePath.isNotEmpty &&
          _normalizeVideoComparisonPath(clip.videoFilePath) == normalizedPath) {
        return true;
      }
      if (clip.developedVideoPath != null &&
          clip.developedVideoPath!.isNotEmpty &&
          _normalizeVideoComparisonPath(clip.developedVideoPath!) ==
              normalizedPath) {
        return true;
      }
      if (clip.xmpSidecarPath != null &&
          clip.xmpSidecarPath!.isNotEmpty &&
          _normalizeVideoComparisonPath(clip.xmpSidecarPath!) ==
              normalizedPath) {
        return true;
      }
    }
    return false;
  }

  /// Writes `roll/pending_video_recording.json` immediately after the native
  /// recorder begins writing fragments so a mid-recording OS kill can adopt the
  /// surviving clip with full stock/recipe/GPS/timestamp metadata on reopen.
  Future<void> _persistActiveVideoRecordingWal(
    StartedVideoRecordingInfo startedInfo, {
    required GpsCoordinates? gps,
  }) async {
    final trimmedPath = startedInfo.videoFilePath.trim();
    if (trimmedPath.isEmpty) {
      return;
    }
    final cur = _currentStateOrNull;
    if (cur == null) {
      return;
    }
    final rollDir = _ref.read(storageLocationsProvider).rollDir;
    final shutterInstant = _snapshotShutterInstant();
    final activeLutId = cur.activeSavedCubeLutId;
    final lutMix = (activeLutId != null || cur.customLutSummary != null)
        ? cur.proStudioPrefs.customLutMixStrength
        : null;
    final entry = PendingVideoRecordingEntry(
      videoFilePath: PendingVideoRecordingEntry.relativizeUnderRollDir(
        trimmedPath,
        rollDir,
      ),
      xmpSidecarPath:
          startedInfo.xmpSidecarPath != null &&
              startedInfo.xmpSidecarPath!.trim().isNotEmpty
          ? PendingVideoRecordingEntry.relativizeUnderRollDir(
              startedInfo.xmpSidecarPath!,
              rollDir,
            )
          : null,
      capturedAtEpochMs: shutterInstant.instant.toUtc().millisecondsSinceEpoch,
      utcOffsetMinutes: shutterInstant.timestamp.utcOffsetMinutes,
      width: startedInfo.width,
      height: startedInfo.height,
      fps: startedInfo.fps,
      orientationDegrees: startedInfo.orientationDegrees,
      is10BitLog: startedInfo.is10BitLog,
      logSource: startedInfo.logSource,
      logSourceLabel: cur.logSourceLabel,
      stockId: cur.activeStockId,
      pushPullStop: cur.activePushPullStop,
      recipeJson: _bridge.toJson(cur.effectiveLiveOrCaptureRecipe),
      savedCubeLutId: activeLutId,
      customLutMixStrength: lutMix,
      gps: gps,
    );
    try {
      await _rollStore.persistPendingVideoRecording(entry);
    } on Object catch (err, st) {
      debugPrint(
        'FilmicStudioController: persistPendingVideoRecording failed: $err\n$st',
      );
    }
  }

  /// Clears `pending_video_recording.json` after an aborted/failed stop ONLY
  /// when inspection confirms no playable recording file remains on disk.
  ///
  /// When `inspectVideoClip` returns `null` (inspection unavailable or
  /// transient channel failure), preserves the WAL intact so the clip is never
  /// orphaned.
  Future<void> _clearPendingVideoRecordingIfNoValidFile(
    String? videoFilePath,
  ) async {
    final trimmed = videoFilePath?.trim() ?? '';
    if (trimmed.isNotEmpty) {
      final inspection = await _cameraService.inspectVideoClip(trimmed);
      if (inspection == null) {
        debugPrint(
          'FilmicStudioController: inspectVideoClip unavailable for $trimmed; keeping pending video WAL intact',
        );
        return;
      }
      if (inspection.valid && inspection.durationMs > 0) {
        return;
      }
    }
    try {
      await _rollStore.clearPendingVideoRecording();
    } on Object catch (err, st) {
      debugPrint(
        'FilmicStudioController: clearPendingVideoRecording failed: $err\n$st',
      );
    }
  }

  /// Deletes unreferenced partial video/XMP files produced by a recording
  /// cancelled while arming and clears `pending_video_recording.json`
  /// unconditionally so the cancelled take cannot resurrect on cold reopen.
  Future<void> _discardCancelledArmingVideoArtifacts(
    Iterable<String?> candidatePaths,
  ) async {
    final uniquePaths = <String>{
      for (final raw in candidatePaths)
        if (raw != null && raw.trim().isNotEmpty) raw.trim(),
    };
    for (final path in uniquePaths) {
      final norm = _normalizeVideoComparisonPath(path);
      if (norm.isNotEmpty && !_isVideoPathReferencedInRoll(norm)) {
        await _deleteFileQuietly(path);
      }
    }
    try {
      await _rollStore.clearPendingVideoRecording();
    } on Object catch (err, st) {
      debugPrint(
        'FilmicStudioController: clearPendingVideoRecording after cancelled arming failed: $err\n$st',
      );
    }
  }

  /// Checks `roll/pending_video_recording.json` after returning from the
  /// background and adopts any clip finalized natively while paused.
  Future<void> _reconcilePendingVideoRecordingOnResume(Object session) async {
    final cur = _currentStateOrNull;
    if (cur == null ||
        !identical(_session, session) ||
        _isRecordingActiveOrArming ||
        cur.recordingState is RecordingFinalizing) {
      return;
    }
    final pending = await _rollStore.loadPendingVideoRecording();
    if (pending == null || !identical(_session, session)) {
      return;
    }
    await _recoverInterruptedVideoRecordingIfNeeded(session, pending);
  }

  /// Cold-boot recovery entry point for `roll/pending_video_recording.json`:
  /// inspects surviving fragments on disk, deduplicates against the restored
  /// roll, adopts valid clips into `capturedVideoClips` before clearing the WAL,
  /// and deletes empty/unrecoverable partial files cleanly.
  Future<bool> _recoverInterruptedVideoRecordingIfNeeded(
    Object session,
    PendingVideoRecordingEntry? entry,
  ) async {
    if (entry == null || !identical(_session, session)) {
      return false;
    }
    final rollDir = _ref.read(storageLocationsProvider).rollDir;
    final rollVideosDir = joinPlatformStoragePath(
      rollDir,
      StorageConstants.videoNegativesSubdir,
    );
    final resolvedVideoPath = PendingVideoRecordingEntry.resolveAgainstRollDir(
      entry.videoFilePath,
      rollDir,
    );
    final resolvedXmpPath = entry.xmpSidecarPath != null
        ? PendingVideoRecordingEntry.resolveAgainstRollDir(
            entry.xmpSidecarPath!,
            rollDir,
          )
        : null;
    final normPrimary = _normalizeVideoComparisonPath(resolvedVideoPath);
    final primaryBaseName = normPrimary
        .split(StorageConstants.rollKeySeparator)
        .last;
    final fallbackVideoPath = primaryBaseName.isNotEmpty
        ? joinPlatformStoragePath(rollVideosDir, primaryBaseName)
        : null;
    final normFallback = fallbackVideoPath != null
        ? _normalizeVideoComparisonPath(fallbackVideoPath)
        : null;

    if (_isVideoPathReferencedInRoll(normPrimary) ||
        (normFallback != null && _isVideoPathReferencedInRoll(normFallback))) {
      await _rollStore.clearPendingVideoRecording();
      return false;
    }

    var activeVideoPath = resolvedVideoPath;
    var inspection = await _cameraService.inspectVideoClip(resolvedVideoPath);
    if ((inspection == null ||
            !inspection.valid ||
            inspection.durationMs <= 0) &&
        fallbackVideoPath != null &&
        normFallback != normPrimary) {
      final fallbackInspection = await _cameraService.inspectVideoClip(
        fallbackVideoPath,
      );
      if (fallbackInspection == null) {
        inspection = null;
      } else if (fallbackInspection.valid &&
          fallbackInspection.durationMs > 0) {
        inspection = fallbackInspection;
        activeVideoPath = fallbackVideoPath;
      }
    }
    if (!identical(_session, session)) {
      return false;
    }

    if (inspection == null) {
      debugPrint(
        'FilmicStudioController: inspectVideoClip unavailable for $activeVideoPath; preserving surviving files and pending WAL',
      );
      return false;
    }

    if (!inspection.valid || inspection.durationMs <= 0) {
      final normActive = _normalizeVideoComparisonPath(activeVideoPath);
      if (normActive.isNotEmpty && !_isVideoPathReferencedInRoll(normActive)) {
        await _deleteFileQuietly(activeVideoPath);
      }
      if (resolvedXmpPath != null && resolvedXmpPath.isNotEmpty) {
        final normXmp = _normalizeVideoComparisonPath(resolvedXmpPath);
        if (!_isVideoPathReferencedInRoll(normXmp)) {
          await _deleteFileQuietly(resolvedXmpPath);
        }
      }
      await _rollStore.clearPendingVideoRecording();
      debugPrint(
        'FilmicStudioController: discarded unrecoverable interrupted video recording ($activeVideoPath)',
      );
      return false;
    }

    final adoptedVideoPath =
        await _adoptPurgeableFile(activeVideoPath, rollVideosDir) ??
        activeVideoPath;
    final adoptedXmpPath = resolvedXmpPath != null
        ? (await _adoptPurgeableFile(resolvedXmpPath, rollVideosDir) ??
              resolvedXmpPath)
        : null;
    if (!identical(_session, session)) {
      return false;
    }
    if (_isVideoPathReferencedInRoll(
      _normalizeVideoComparisonPath(adoptedVideoPath),
    )) {
      await _rollStore.clearPendingVideoRecording();
      return false;
    }

    final clipNumber = _captureCounter;
    _captureCounter += 1;
    final clipId =
        '$_recoveredVideoClipIdPrefix${clipNumber.toString().padLeft(_recoveredVideoClipIdPadWidth, _recoveredVideoClipIdPadChar)}';
    final capturedAt = DateTime.fromMillisecondsSinceEpoch(
      entry.capturedAtEpochMs,
      isUtc: true,
    );
    final exportBasename = FmcMediaNaming.nextUniqueBasenameFromTimestamp(
      FmcMediaNaming.captureTimestampFrom(
        capturedAt,
        utcOffsetMinutes: entry.utcOffsetMinutes,
      ),
      _allExistingExportBasenames(),
    );
    final sanitizedRecipe = _bridge.sanitize(
      _bridge.resolveRecipeOrDefault(entry.recipeJson),
    );
    final poster = inspection.posterBmpBytes;
    final hasInspectedGeometry = inspection.width > 0 && inspection.height > 0;
    final recoveredWidth = hasInspectedGeometry
        ? inspection.width
        : entry.width;
    final recoveredHeight = hasInspectedGeometry
        ? inspection.height
        : entry.height;
    final recoveredFps = inspection.fps > 0 ? inspection.fps : entry.fps;
    final recoveredOrientation = hasInspectedGeometry
        ? inspection.orientationDegrees
        : entry.orientationDegrees;
    final shouldAutoSave =
        !kIsWeb && !_currentState.filmRollSession.arePreviewsHidden;
    final recoveredClip = VideoRollItem(
      id: clipId,
      capturedAt: capturedAt,
      utcOffsetMinutes: entry.utcOffsetMinutes,
      videoFilePath: adoptedVideoPath,
      fileStatus: VideoClipFileStatus.recorded,
      xmpSidecarPath: adoptedXmpPath,
      posterBmpBytes: poster,
      rawLogPosterBmpBytes: entry.is10BitLog && poster.isNotEmpty
          ? poster
          : null,
      width: recoveredWidth,
      height: recoveredHeight,
      fps: recoveredFps,
      duration: Duration(milliseconds: inspection.durationMs),
      droppedFrames: 0,
      orientationDegrees: recoveredOrientation,
      is10BitLog: entry.is10BitLog,
      logSource: entry.is10BitLog ? entry.logSource : HardwareLogSource.none,
      logSourceLabel: entry.logSourceLabel,
      stockId: entry.stockId,
      pushPullStop: entry.pushPullStop,
      recipeSnapshot: sanitizedRecipe,
      recordedFrameBmps: poster.isNotEmpty
          ? <Uint8List>[poster]
          : const <Uint8List>[],
      pendingDevelopJobId: _cameraService.supportsVideoDevelop
          ? '$clipId-${entry.capturedAtEpochMs}'
          : null,
      exportBasename: exportBasename,
      pendingLibraryAutoSave: shouldAutoSave,
      hasUnsavedEdits: kIsWeb,
      gps: entry.gps,
      savedCubeLutId: entry.savedCubeLutId,
      customLutMixStrength: entry.customLutMixStrength,
    );

    final cur = _currentState;
    final newestExistingTime = cur.unifiedRollItems.firstOrNull?.capturedAt;
    final shouldSelectRecovered =
        cur.selectedRollItemId == null ||
        newestExistingTime == null ||
        !capturedAt.isBefore(newestExistingTime);
    final mergedClips = FilmicStudioControllerTrashX._insertSortedNewestFirst(
      cur.capturedVideoClips,
      recoveredClip,
      (c) => c.id,
      (c) => c.capturedAt,
    );
    final updatedClips = pruneVideoRollRecordedFrameBmps(
      mergedClips,
      pinnedClipId: clipId,
    );
    _setState(
      cur.copyWith(
        capturedVideoClips: updatedClips,
        selectedRollItemId: shouldSelectRecovered
            ? clipId
            : cur.selectedRollItemId,
        selectedVideoClipId: shouldSelectRecovered
            ? clipId
            : cur.selectedVideoClipId,
        clearInspectedDngMetadata: shouldSelectRecovered,
      ),
    );

    await _rollStore.persistVideoRoll(updatedClips);
    await _rollStore.clearPendingVideoRecording();

    if (!_cameraService.supportsVideoDevelop &&
        shouldAutoSave &&
        identical(_session, session)) {
      await _autoSaveVideoClipToSystemLibrary(recoveredClip);
    }
    return true;
  }

  /// Completes any pending system-library auto-saves for recorded/developed
  /// active video clips that were interrupted before MediaStore / Photos save
  /// finished, while never re-saving explicitly removed exports
  /// (`pendingLibraryAutoSave == false`).
  Future<int> _resumePendingVideoLibraryAutoSaves(Object session) async {
    if (kIsWeb || !identical(_session, session)) {
      return 0;
    }
    final cur = _currentStateOrNull;
    if (cur == null || cur.filmRollSession.arePreviewsHidden) {
      return 0;
    }
    final candidates = <VideoRollItem>[
      for (final clip in cur.capturedVideoClips)
        if (!clip.isTrashed &&
            clip.fileStatus == VideoClipFileStatus.recorded &&
            clip.pendingLibraryAutoSave &&
            (!clip.isSavedToLibrary || clip.hasUnsavedEdits) &&
            (clip.developedVideoPath != null ||
                !_cameraService.supportsVideoDevelop))
          clip,
    ];
    var savedCount = 0;
    for (final candidate in candidates) {
      if (!identical(_session, session)) {
        return savedCount;
      }
      final liveClip = _findVideoClip(candidate.id);
      if (liveClip == null ||
          liveClip.isTrashed ||
          !liveClip.pendingLibraryAutoSave ||
          (liveClip.isSavedToLibrary && !liveClip.hasUnsavedEdits)) {
        continue;
      }
      final savedUri = await _autoSaveVideoClipToSystemLibrary(liveClip);
      if (savedUri != null && savedUri.isNotEmpty) {
        savedCount += 1;
      }
    }
    return savedCount;
  }

  /// Moves clip files that earlier versions recorded into the purgeable
  /// capture cache into the roll's video folder, so Log originals and their
  /// developed positives survive for grading in post (`S7b`).
  Future<void> adoptPurgeableVideoFiles() async {
    final directory = _ref.read(storageLocationsProvider).videoNegativesDir;
    for (final clip in _currentState.capturedVideoClips) {
      final video = await _adoptPurgeableFile(clip.videoFilePath, directory);
      final developed = await _adoptPurgeableFile(
        clip.developedVideoPath,
        directory,
      );
      final xmp = await _adoptPurgeableFile(clip.xmpSidecarPath, directory);
      if (video == null && developed == null && xmp == null) {
        continue;
      }
      _updateVideoClip(
        clip.id,
        (c) => c.copyWith(
          videoFilePath: video ?? c.videoFilePath,
          developedVideoPath: developed ?? c.developedVideoPath,
          xmpSidecarPath: xmp ?? c.xmpSidecarPath,
        ),
        persistToDisk: true,
      );
    }
  }

  /// New path of [path] after moving it out of a purgeable cache into
  /// [directory]; `null` when it is elsewhere, missing, or cannot move.
  Future<String?> _adoptPurgeableFile(String? path, String directory) async {
    if (path == null) {
      return null;
    }
    final normalized = normalizeStoragePathSeparators(path);
    if (!normalized.contains(StorageConstants.purgeableCacheSegment) &&
        !normalized.contains(StorageConstants.androidPurgeableCacheSegment) &&
        !normalized.contains(StorageConstants.videoCapturesTempSubdir)) {
      return null;
    }
    try {
      return await _cameraService.relocateVideoFile(path, directory);
    } on Object catch (err) {
      debugPrint('FilmicStudioController: could not keep $path: $err');
      return null;
    }
  }

  Future<void> _deleteFileQuietly(String path) async {
    try {
      await _cameraService.deleteVideoFile(path);
    } on Object catch (err) {
      debugPrint('FilmicStudioController: could not delete $path: $err');
    }
  }
}
