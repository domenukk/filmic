part of 'filmic_controller.dart';

const Duration _quickUndoBannerDuration = Duration(seconds: 6);
const int _maxQuickUndoHistoryEntries = 32;

final Expando<_ControllerQuickUndoHistory> _quickUndoHistoryByController =
    Expando<_ControllerQuickUndoHistory>('quickUndoHistory');

final class _QuickUndoStackEntry {
  _QuickUndoStackEntry({
    required this.id,
    required this.label,
    required this.actionKind,
    this.photoSnapshot,
    this.videoSnapshot,
    this.originalIndex,
    this.previousPhotoFrameConfig,
    this.previousPrintWithBorders,
    this.batchTrashedPhotos = const <CapturedFrameRecord>[],
    this.batchTrashedVideos = const <VideoRollItem>[],
    this.batchRestoredPhotos = const <CapturedFrameRecord>[],
    this.batchRestoredVideos = const <VideoRollItem>[],
    this.batchPrunedPhotos = const <CapturedFrameRecord>[],
    this.createdStackRenderId,
    this.createdVideoRenderId,
    this.previousActiveRenderId,
    this.needsArchiveRedevelop = false,
  });

  final int id;
  final String label;
  final QuickUndoActionKind actionKind;
  final CapturedFrameRecord? photoSnapshot;
  final VideoRollItem? videoSnapshot;
  final int? originalIndex;
  final PhotoFrameConfig? previousPhotoFrameConfig;
  final bool? previousPrintWithBorders;
  final List<CapturedFrameRecord> batchTrashedPhotos;
  final List<VideoRollItem> batchTrashedVideos;
  final List<CapturedFrameRecord> batchRestoredPhotos;
  final List<VideoRollItem> batchRestoredVideos;
  final List<CapturedFrameRecord> batchPrunedPhotos;
  final String? createdStackRenderId;
  final String? createdVideoRenderId;
  final String? previousActiveRenderId;
  bool needsArchiveRedevelop;

  bool get isRawPruneAction =>
      actionKind == QuickUndoActionKind.pruneRaw ||
      actionKind == QuickUndoActionKind.pruneAllRaws;

  Iterable<String> get prunedPhotoIds => !isRawPruneAction
      ? const <String>[]
      : (batchPrunedPhotos.isNotEmpty
          ? batchPrunedPhotos.map((p) => p.id)
          : <String>[if (photoSnapshot != null) photoSnapshot!.id]);

  bool referencesItemId(String targetId) =>
      createdStackRenderId == targetId ||
      createdVideoRenderId == targetId ||
      photoSnapshot?.id == targetId ||
      videoSnapshot?.id == targetId ||
      batchTrashedPhotos.any((p) => p.id == targetId) ||
      batchTrashedVideos.any((v) => v.id == targetId) ||
      batchRestoredPhotos.any((p) => p.id == targetId) ||
      batchRestoredVideos.any((v) => v.id == targetId) ||
      batchPrunedPhotos.any((p) => p.id == targetId);

  _QuickUndoStackEntry? withoutItemIds(Set<String> ids) {
    if (!ids.any(referencesItemId)) {
      return this;
    }
    if ((createdStackRenderId != null && ids.contains(createdStackRenderId)) ||
        (createdVideoRenderId != null && ids.contains(createdVideoRenderId))) {
      return null;
    }
    final nextPhoto = (photoSnapshot != null && ids.contains(photoSnapshot!.id))
        ? null
        : photoSnapshot;
    final nextVideo = (videoSnapshot != null && ids.contains(videoSnapshot!.id))
        ? null
        : videoSnapshot;
    final nextBatchTrashedPhotos = batchTrashedPhotos
        .where((p) => !ids.contains(p.id))
        .toList(growable: false);
    final nextBatchTrashedVideos = batchTrashedVideos
        .where((v) => !ids.contains(v.id))
        .toList(growable: false);
    final nextBatchRestoredPhotos = batchRestoredPhotos
        .where((p) => !ids.contains(p.id))
        .toList(growable: false);
    final nextBatchRestoredVideos = batchRestoredVideos
        .where((v) => !ids.contains(v.id))
        .toList(growable: false);
    final nextBatchPrunedPhotos = batchPrunedPhotos
        .where((p) => !ids.contains(p.id))
        .toList(growable: false);

    final bool hasSurvivingTarget = switch (actionKind) {
      QuickUndoActionKind.trashPhoto =>
        nextBatchTrashedPhotos.isNotEmpty || nextPhoto != null,
      QuickUndoActionKind.trashVideo =>
        nextBatchTrashedVideos.isNotEmpty || nextVideo != null,
      QuickUndoActionKind.restorePhoto ||
      QuickUndoActionKind.restoreVideo =>
        nextBatchRestoredPhotos.isNotEmpty ||
            nextBatchRestoredVideos.isNotEmpty ||
            nextPhoto != null ||
            nextVideo != null,
      QuickUndoActionKind.photoLookOrFrameEdit =>
        createdStackRenderId != null ||
            createdVideoRenderId != null ||
            nextPhoto != null ||
            nextVideo != null ||
            previousPhotoFrameConfig != null ||
            previousPrintWithBorders != null,
      QuickUndoActionKind.pruneRaw ||
      QuickUndoActionKind.pruneAllRaws =>
        nextBatchPrunedPhotos.isNotEmpty || nextPhoto != null,
    };
    if (!hasSurvivingTarget) {
      return null;
    }
    final resolvedActionKind =
        (actionKind == QuickUndoActionKind.restorePhoto &&
                nextBatchRestoredPhotos.isEmpty &&
                nextPhoto == null &&
                (nextBatchRestoredVideos.isNotEmpty || nextVideo != null))
            ? QuickUndoActionKind.restoreVideo
            : actionKind;
    return _QuickUndoStackEntry(
      id: id,
      label: label,
      actionKind: resolvedActionKind,
      photoSnapshot: isRawPruneAction && nextBatchPrunedPhotos.length == 1
          ? nextBatchPrunedPhotos.first
          : nextPhoto,
      videoSnapshot: nextVideo,
      originalIndex: originalIndex,
      previousPhotoFrameConfig: previousPhotoFrameConfig,
      previousPrintWithBorders: previousPrintWithBorders,
      batchTrashedPhotos: nextBatchTrashedPhotos,
      batchTrashedVideos: nextBatchTrashedVideos,
      batchRestoredPhotos: nextBatchRestoredPhotos,
      batchRestoredVideos: nextBatchRestoredVideos,
      batchPrunedPhotos: nextBatchPrunedPhotos,
      createdStackRenderId: createdStackRenderId,
      createdVideoRenderId: createdVideoRenderId,
      previousActiveRenderId: previousActiveRenderId,
      needsArchiveRedevelop: needsArchiveRedevelop,
    );
  }
}

final class _ControllerQuickUndoHistory {
  final List<_QuickUndoStackEntry> entries = <_QuickUndoStackEntry>[];
  final Map<String, CapturedFrameRecord> pendingPreEditSnapshots =
      <String, CapturedFrameRecord>{};
  int nextBannerId = 1;
  String? coalesceRedevelopForFrameId;
  int suppressImplicitRedevelopDepth = 0;
  bool isApplyingMutation = false;
  Timer? bannerTimer;

  String? get topLabel => entries.isEmpty ? null : entries.last.label;

  Set<String> collectAllPrunedPhotoIds() => <String>{
        for (final entry in entries) ...entry.prunedPhotoIds,
      };

  void cancelTimer() {
    bannerTimer?.cancel();
    bannerTimer = null;
  }

  void clear() {
    cancelTimer();
    entries.clear();
    pendingPreEditSnapshots.clear();
    coalesceRedevelopForFrameId = null;
    suppressImplicitRedevelopDepth = 0;
    isApplyingMutation = false;
  }

  ({QuickUndoBannerState banner, Set<String> evictedPrunedIds}) push(
    _QuickUndoStackEntry Function(int id) buildEntry, {
    void Function(_QuickUndoStackEntry evicted)? onEvictEntry,
  }) {
    final id = nextBannerId;
    nextBannerId += 1;
    final created = buildEntry(id);
    entries.add(created);
    final evictedPrunedIds = <String>{};
    while (entries.length > _maxQuickUndoHistoryEntries) {
      final evicted = entries.removeAt(0);
      evictedPrunedIds.addAll(evicted.prunedPhotoIds);
      onEvictEntry?.call(evicted);
    }
    return (
      banner: QuickUndoBannerState(
        id: id,
        label: created.label,
        actionKind: created.actionKind,
      ),
      evictedPrunedIds: evictedPrunedIds,
    );
  }
}

/// 1-tap Darkroom Quick Undo stack, banner timer lifecycle, workspace-aware
/// `Ctrl+Z` dispatch, and undo handlers (including zero-RAM shared-RAW prune
/// restore, `RAW-only` render restore, and new stacked render rollback) for
/// [FilmicStudioController].
extension FilmicStudioControllerQuickUndoX on FilmicStudioController {
  _ControllerQuickUndoHistory get _quickUndoHistory =>
      _quickUndoHistoryByController[this] ??= _ControllerQuickUndoHistory();

  void _purgeSupersededPrunedNegatives(Set<String> frameIds) {
    if (frameIds.isEmpty) {
      return;
    }
    try {
      unawaited(_rollStore.purgePrunedFrameNegatives(frameIds));
    } on Object catch (err) {
      debugPrint(
        'FilmicStudioController: purgePrunedFrameNegatives failed: $err',
      );
    }
  }

  /// Evicts all RAW-prune QuickUndo entries after physical `.pruned.dng` files
  /// have been permanently reclaimed from disk (`reclaimPrunedRawSpaceNow` /
  /// `clearTemporaryAndExportCaches`).
  bool _evictAllRawPruneQuickUndoEntries() {
    final history = _quickUndoHistoryByController[this];
    if (history == null || history.entries.isEmpty) {
      return false;
    }
    final activeBannerId = _currentStateOrNull?.quickUndoBanner?.id;
    var removedActiveBanner = false;
    history.entries.removeWhere((entry) {
      if (!entry.isRawPruneAction) {
        return false;
      }
      if (entry.id == activeBannerId) {
        removedActiveBanner = true;
      }
      return true;
    });
    if (removedActiveBanner || history.entries.isEmpty) {
      history.cancelTimer();
    }
    return removedActiveBanner;
  }

  void _resetQuickUndoHistory() {
    final existing = _quickUndoHistoryByController[this];
    if (existing == null) {
      return;
    }
    final prunedIds = existing.collectAllPrunedPhotoIds();
    existing.clear();
    _quickUndoHistoryByController[this] = null;
    _purgeSupersededPrunedNegatives(prunedIds);
  }

  void _runWithImplicitRedevelopSuppressed(void Function() action) {
    final history = _quickUndoHistory;
    history.suppressImplicitRedevelopDepth += 1;
    try {
      action();
    } finally {
      history.suppressImplicitRedevelopDepth -= 1;
    }
  }

  void _commitTrashOrUndoState(FilmicStudioState next) {
    final history = _quickUndoHistory;
    final previousFlag = history.isApplyingMutation;
    history.isApplyingMutation = true;
    try {
      _setState(next);
    } finally {
      history.isApplyingMutation = previousFlag;
    }
  }

  void _commitPoppedUndoState(
    FilmicStudioState base,
    String? remainingTopLabel,
  ) =>
      _commitTrashOrUndoState(
        base.copyWith(
          clearQuickUndoBanner: true,
          quickUndoStackLabel: remainingTopLabel,
          clearQuickUndoStackLabel: remainingTopLabel == null,
        ),
      );

  void _registerPendingPreEditPhotoSnapshot(CapturedFrameRecord snapshot) {
    _quickUndoHistory.pendingPreEditSnapshots[snapshot.id] = snapshot;
  }

  void _armQuickUndoBannerTimer(int bannerId) {
    final history = _quickUndoHistory;
    history.cancelTimer();
    if (_captureWorker.runsSynchronouslyInTests) {
      return;
    }
    final activeSession = _session;
    history.bannerTimer = Timer(_quickUndoBannerDuration, () {
      history.bannerTimer = null;
      if (_session == null || !identical(_session, activeSession)) {
        return;
      }
      final current = _currentStateOrNull;
      if (current != null && current.quickUndoBanner?.id == bannerId) {
        _commitTrashOrUndoState(current.copyWith(clearQuickUndoBanner: true));
      }
    });
  }

  QuickUndoBannerState _pushQuickUndoEntry({
    required String label,
    required QuickUndoActionKind actionKind,
    CapturedFrameRecord? photoSnapshot,
    VideoRollItem? videoSnapshot,
    int? originalIndex,
    PhotoFrameConfig? previousPhotoFrameConfig,
    bool? previousPrintWithBorders,
    List<CapturedFrameRecord> batchTrashedPhotos =
        const <CapturedFrameRecord>[],
    List<VideoRollItem> batchTrashedVideos = const <VideoRollItem>[],
    List<CapturedFrameRecord> batchRestoredPhotos =
        const <CapturedFrameRecord>[],
    List<VideoRollItem> batchRestoredVideos = const <VideoRollItem>[],
    List<CapturedFrameRecord> batchPrunedPhotos = const <CapturedFrameRecord>[],
    String? createdStackRenderId,
    String? createdVideoRenderId,
    String? previousActiveRenderId,
    bool needsArchiveRedevelop = false,
  }) {
    final evictedDevelopedVideoPaths = <String>[];
    final (:banner, :evictedPrunedIds) = _quickUndoHistory.push(
      (id) => _QuickUndoStackEntry(
        id: id,
        label: label,
        actionKind: actionKind,
        photoSnapshot: photoSnapshot,
        videoSnapshot: videoSnapshot,
        originalIndex: originalIndex,
        previousPhotoFrameConfig: previousPhotoFrameConfig,
        previousPrintWithBorders: previousPrintWithBorders,
        batchTrashedPhotos: batchTrashedPhotos,
        batchTrashedVideos: batchTrashedVideos,
        batchRestoredPhotos: batchRestoredPhotos,
        batchRestoredVideos: batchRestoredVideos,
        batchPrunedPhotos: batchPrunedPhotos,
        createdStackRenderId: createdStackRenderId,
        createdVideoRenderId: createdVideoRenderId,
        previousActiveRenderId: previousActiveRenderId,
        needsArchiveRedevelop: needsArchiveRedevelop,
      ),
      onEvictEntry: (evicted) {
        final dev = evicted.videoSnapshot?.developedVideoPath;
        if (dev != null && dev.isNotEmpty) {
          evictedDevelopedVideoPaths.add(dev);
        }
      },
    );
    _purgeSupersededPrunedNegatives(evictedPrunedIds);
    for (final path in evictedDevelopedVideoPaths) {
      if (!_isVideoDevelopedPathReferenced(path)) {
        unawaited(_deleteFileQuietly(path));
      }
    }
    _armQuickUndoBannerTimer(banner.id);
    return banner;
  }

  /// True when [developedPath] is still referenced by any active, trashed, or
  /// undoable [VideoRollItem] snapshot, so instant Quick Undo never restores a
  /// deleted graded `.mp4`.
  bool _isVideoDevelopedPathReferenced(String developedPath) {
    final state = _currentStateOrNull;
    if (state != null) {
      for (final c in state.capturedVideoClips) {
        if (c.developedVideoPath == developedPath ||
            c.videoFilePath == developedPath) {
          return true;
        }
      }
      for (final c in state.trashedVideoClips) {
        if (c.developedVideoPath == developedPath ||
            c.videoFilePath == developedPath) {
          return true;
        }
      }
    }
    final history = _quickUndoHistoryByController[this];
    if (history != null) {
      for (final entry in history.entries) {
        if (entry.videoSnapshot?.developedVideoPath == developedPath) {
          return true;
        }
        for (final v in entry.batchTrashedVideos) {
          if (v.developedVideoPath == developedPath) {
            return true;
          }
        }
      }
    }
    return false;
  }

  QuickUndoBannerState _pushPhotoLookOrFrameQuickUndo({
    required String label,
    CapturedFrameRecord? previousPhoto,
    VideoRollItem? previousVideo,
    PhotoFrameConfig? previousPhotoFrameConfig,
    bool? previousPrintWithBorders,
    required bool needsArchiveRedevelop,
    String? coalesceRedevelopForFrameId,
  }) {
    _quickUndoHistory.coalesceRedevelopForFrameId = coalesceRedevelopForFrameId;
    return _pushQuickUndoEntry(
      label: label,
      actionKind: QuickUndoActionKind.photoLookOrFrameEdit,
      photoSnapshot: previousPhoto,
      videoSnapshot: previousVideo,
      previousPhotoFrameConfig: previousPhotoFrameConfig,
      previousPrintWithBorders: previousPrintWithBorders,
      needsArchiveRedevelop: needsArchiveRedevelop,
    );
  }

  FilmicStudioState _interceptStateForImplicitPhotoQuickUndo(
    FilmicStudioState? prev,
    FilmicStudioState next,
  ) {
    final history = _quickUndoHistoryByController[this];
    if (prev == null ||
        (history?.isApplyingMutation ?? false) ||
        (history != null && history.suppressImplicitRedevelopDepth > 0) ||
        next.filmLabGradesSelectedPhoto ||
        identical(prev.capturedRoll, next.capturedRoll) ||
        prev.capturedRoll.length != next.capturedRoll.length) {
      return next;
    }

    int changedIdx = -1;
    for (var i = 0; i < next.capturedRoll.length; i++) {
      if (!identical(prev.capturedRoll[i], next.capturedRoll[i])) {
        if (changedIdx >= 0 ||
            prev.capturedRoll[i].id != next.capturedRoll[i].id) {
          return next;
        }
        changedIdx = i;
      }
    }
    if (changedIdx < 0) {
      return next;
    }

    final prevFrame = prev.capturedRoll[changedIdx];
    final nextFrame = next.capturedRoll[changedIdx];
    if (prevFrame.isDeveloping ||
        nextFrame.isDeveloping ||
        !nextFrame.hasLoadedPreview) {
      return next;
    }
    final isPurePreviewHydration = !prevFrame.hasLoadedPreview &&
        identical(prevFrame.developed.scopes, nextFrame.developed.scopes) &&
        prevFrame.developed.developedSizeBytes ==
            nextFrame.developed.developedSizeBytes &&
        prevFrame.stockPreset.id == nextFrame.stockPreset.id &&
        prevFrame.recipeSnapshot == nextFrame.recipeSnapshot &&
        prevFrame.pushPullStop == nextFrame.pushPullStop &&
        prevFrame.cropFactor == nextFrame.cropFactor &&
        prevFrame.showFullNegative == nextFrame.showFullNegative &&
        !(history?.pendingPreEditSnapshots.containsKey(nextFrame.id) ?? false);
    if (isPurePreviewHydration) {
      return next;
    }

    final lookOrDevelopedChanged =
        !identical(prevFrame.developed, nextFrame.developed) ||
            prevFrame.stockPreset.id != nextFrame.stockPreset.id ||
            prevFrame.recipeSnapshot != nextFrame.recipeSnapshot;
    if (!lookOrDevelopedChanged) {
      return next;
    }

    final activeHistory = _quickUndoHistory;
    if (activeHistory.coalesceRedevelopForFrameId == nextFrame.id) {
      activeHistory.coalesceRedevelopForFrameId = null;
      if (activeHistory.entries.isNotEmpty) {
        activeHistory.entries.last.needsArchiveRedevelop = true;
      }
      return next;
    }

    final preEditSnapshot =
        activeHistory.pendingPreEditSnapshots.remove(nextFrame.id);
    final snapshotToRestore = preEditSnapshot ?? prevFrame;
    final lookName = nextFrame.recipeSnapshot.name.isNotEmpty
        ? nextFrame.recipeSnapshot.name
        : nextFrame.stockPreset.name;
    final label = preEditSnapshot != null
        ? 'Edited ${nextFrame.id}'
        : 'Applied $lookName · ${nextFrame.id}';
    final banner = _pushQuickUndoEntry(
      label: label,
      actionKind: QuickUndoActionKind.photoLookOrFrameEdit,
      photoSnapshot: snapshotToRestore,
      needsArchiveRedevelop: true,
    );
    return next.copyWith(
      quickUndoBanner: banner,
      quickUndoStackLabel: banner.label,
    );
  }

  /// Dismisses the floating Darkroom Quick Undo banner while keeping the action
  /// available on the Quick Undo stack for top-bar Undo and `Ctrl+Z`.
  void dismissQuickUndoBanner() {
    _quickUndoHistory.cancelTimer();
    final current = _currentStateOrNull;
    if (current != null && current.quickUndoBanner != null) {
      _commitTrashOrUndoState(current.copyWith(clearQuickUndoBanner: true));
    }
  }

  /// Workspace-aware Undo triggered by `Ctrl+Z` / `Cmd+Z`.
  void undoInActiveWorkspace() {
    final current = _currentStateOrNull;
    if (current == null) {
      return;
    }
    if ((current.activeWorkspace == WorkspaceTab.darkroom ||
            current.activeWorkspace == WorkspaceTab.diagnostics) &&
        !current.filmLabGradesSelectedPhoto) {
      if (current.canQuickUndo && _quickUndoHistory.entries.isNotEmpty) {
        unawaited(undoLastQuickAction());
      } else if (current.canUndoEdit) {
        undoEdit();
      }
      return;
    }
    if (!undoEdit() && _quickUndoHistory.entries.isNotEmpty) {
      unawaited(undoLastQuickAction());
    }
  }

  /// Reverts the most recent reversible Darkroom action on the Quick Undo stack.
  Future<void> undoLastQuickAction() {
    final history = _quickUndoHistory;
    if (history.entries.isEmpty) {
      return SynchronousFuture<void>(null);
    }
    history.cancelTimer();
    final entry = history.entries.removeLast();
    final remainingTopLabel = history.topLabel;
    unawaited(FilmicHapticService.instance.trigger(HapticPattern.dialDetent));

    return switch (entry.actionKind) {
      QuickUndoActionKind.trashPhoto =>
        _undoTrashPhoto(entry, remainingTopLabel),
      QuickUndoActionKind.trashVideo =>
        _undoTrashVideo(entry, remainingTopLabel),
      QuickUndoActionKind.restorePhoto ||
      QuickUndoActionKind.restoreVideo =>
        _undoRestoreAction(entry, remainingTopLabel),
      QuickUndoActionKind.photoLookOrFrameEdit =>
        _undoPhotoLookOrFrameEdit(entry, remainingTopLabel),
      QuickUndoActionKind.pruneRaw ||
      QuickUndoActionKind.pruneAllRaws =>
        _undoPruneRaw(entry, remainingTopLabel),
    };
  }
}
