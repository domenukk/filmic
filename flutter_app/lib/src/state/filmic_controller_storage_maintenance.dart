part of 'filmic_controller.dart';

/// Private app storage breakdown calculation, temporary/export cache cleanup,
/// and actionable blocked-shutter feedback for [FilmicStudioController].
extension FilmicStudioControllerStorageMaintenanceX on FilmicStudioController {
  Set<String> _collectProtectedInFlightPaths(FilmicStudioState current) {
    final paths = <String>{
      ..._captureQueue.activeAndQueuedPaths,
      for (final latent in current.multiExposureSession.latentFrames)
        if (latent.rawNegativePath != null) latent.rawNegativePath!,
      for (final clip in current.capturedVideoClips) ...<String>[
        clip.videoFilePath,
        if (clip.developedVideoPath != null) clip.developedVideoPath!,
        if (clip.xmpSidecarPath != null) clip.xmpSidecarPath!,
      ],
      for (final clip in current.trashedVideoClips) ...<String>[
        clip.videoFilePath,
        if (clip.developedVideoPath != null) clip.developedVideoPath!,
        if (clip.xmpSidecarPath != null) clip.xmpSidecarPath!,
      ],
    };
    for (final entry in _fileBackedCapturePaths.entries) {
      if (_inFlightCaptureFlushes.containsKey(entry.key)) {
        paths.add(entry.value.jpegPath);
        if (entry.value.dngPath != null) {
          paths.add(entry.value.dngPath!);
        }
        if (entry.value.originalJpegPath != null) {
          paths.add(entry.value.originalJpegPath!);
        }
      }
    }
    return paths;
  }

  /// Computes exact on-disk byte totals across roll RAWs, developed photos,
  /// `roll/videos`, and temp/cache/exports directories (or best-effort tally on Web).
  Future<void> refreshStorageBreakdown() async {
    final session = _session;
    final current = _currentStateOrNull;
    if (session == null || current == null) {
      return;
    }
    final locations = _ref.read(storageLocationsProvider);
    final breakdown = await StorageMaintenanceService.computeBreakdown(
      locations: locations,
      activePhotos: current.capturedRoll,
      trashedPhotos: current.trashedRoll,
      activeVideos: current.capturedVideoClips,
      trashedVideos: current.trashedVideoClips,
    );
    if (!identical(_session, session)) {
      return;
    }
    final latest = _currentStateOrNull;
    if (latest != null && latest.storageBreakdown != breakdown) {
      _runWithImplicitRedevelopSuppressed(() {
        _setState(latest.copyWith(storageBreakdown: breakdown));
      });
    }
  }

  /// Deletes stale files in `cache/captures`, `filmic_video_captures`, share
  /// staging, `exportsDir`, and any remaining soft-pruned `*.pruned.dng` blobs
  /// excluding active in-flight capture/develop paths, refreshes
  /// `storageBreakdown`, emits a single `CaptureStatusSucceeded`, and returns
  /// exact reclaimed bytes.
  Future<int> clearTemporaryAndExportCaches() async {
    final session = _session;
    final current = _currentStateOrNull;
    if (session == null || current == null) {
      return 0;
    }
    final locations = _ref.read(storageLocationsProvider);
    final protectedPaths = _collectProtectedInFlightPaths(current);
    final clearedBytes =
        await StorageMaintenanceService.clearTemporaryAndExportCaches(
          locations: locations,
          protectedPaths: protectedPaths,
        );
    if (!identical(_session, session)) {
      return clearedBytes;
    }
    final storeReclaimed = await _rollStore.reclaimPrunedNegatives();
    final reclaimedBytes = clearedBytes + storeReclaimed;
    if (!identical(_session, session)) {
      return reclaimedBytes;
    }
    await refreshStorageBreakdown();
    if (!identical(_session, session)) {
      return reclaimedBytes;
    }
    final latest = _currentStateOrNull;
    if (latest != null) {
      final evictedPruneBanner = _evictAllRawPruneQuickUndoEntries();
      final topUndoLabel = _quickUndoHistory.topLabel;
      final summary = reclaimedBytes > 0
          ? '${StorageConstants.clearedTempCachePrefix}'
                '${FmcByteFormat.formatBytes(reclaimedBytes)}'
                '${StorageConstants.clearedTempCacheSuffix}'
          : StorageConstants.clearedTempCacheZeroMessage;
      _runWithImplicitRedevelopSuppressed(() {
        _setState(
          latest.copyWith(
            clearLastExportedBundle: true,
            clearQuickUndoBanner: evictedPruneBanner,
            quickUndoStackLabel: topUndoLabel,
            clearQuickUndoStackLabel: topUndoLabel == null,
            captureStatus: CaptureStatusSucceeded(
              summary: summary,
              processingTimeMs: AppConstants.nominalFastActionProcessingTimeMs,
            ),
          ),
        );
      });
    }
    return reclaimedBytes;
  }

  /// Invoked when the user taps the shutter while `!canReleaseShutter`:
  /// fires tactile warning feedback and surfaces an actionable status prompt
  /// (plus `showRewindRollPromptBanner: true` when a strict No-Peeking roll is full).
  Future<void> notifyBlockedShutterTap() {
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.evThird));
    final cur = _currentStateOrNull;
    if (cur == null) {
      return SynchronousFuture<void>(null);
    }
    _disarmErrorStatusTimer();
    final isPhotoCapture =
        cur.captureMode != CaptureMode.video && !cur.isRecordingVideo;
    if (isPhotoCapture &&
        cur.filmRollSession.isRollFinished &&
        cur.filmRollSession.noPeeking) {
      _setState(
        cur.copyWith(
          showRewindRollPromptBanner: true,
          captureStatus: const CaptureStatusFailed(
            errorMessage: StringConstants.rollFinishedRewindFirst,
          ),
        ),
      );
      return SynchronousFuture<void>(null);
    }
    if (_isCapturingStill || cur.inFlightCaptureFrameId != null) {
      _setState(
        cur.copyWith(
          captureStatus: const CaptureStatusFailed(
            errorMessage: StorageConstants.shutterBlockedCaptureInFlightMessage,
          ),
        ),
      );
      return SynchronousFuture<void>(null);
    }
    if (cur.isRollRestoring) {
      _setState(
        cur.copyWith(
          captureStatus: const CaptureStatusFailed(
            errorMessage: StorageConstants.shutterBlockedRollRestoringMessage,
          ),
        ),
      );
      return SynchronousFuture<void>(null);
    }
    if (cur.feedSourceMode == CameraFeedSourceMode.webOrDeviceCamera &&
        cur.liveCameraStatus is LiveCameraConnecting) {
      _setState(
        cur.copyWith(
          captureStatus: const CaptureStatusFailed(
            errorMessage:
                StorageConstants.shutterBlockedCameraConnectingMessage,
          ),
        ),
      );
      return SynchronousFuture<void>(null);
    }
    _setState(
      cur.copyWith(
        captureStatus: const CaptureStatusFailed(
          errorMessage: StringConstants.liveCameraNotStreaming,
        ),
      ),
    );
    return SynchronousFuture<void>(null);
  }
}
